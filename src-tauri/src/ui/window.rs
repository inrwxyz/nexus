//! Pure Win32 frameless Direct2D window, tray icon, keyboard/mouse input, and event pump.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    InvalidateRect, ReleaseDC, SelectObject, ValidateRect, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_RETURN,
    VK_SHIFT,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, IsZoomed, KillTimer,
    LoadCursorW, LoadImageW, PostMessageW, PostQuitMessage, RegisterClassExW, SendMessageW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu,
    TranslateMessage, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HTCAPTION, HTCLIENT,
    IDC_ARROW, IDC_HAND, IDC_IBEAM, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, MF_STRING, MSG,
    NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXPADDEDBORDER, SM_CXSCREEN, SM_CYFRAME, SM_CYSCREEN,
    SWP_FRAMECHANGED, SWP_NOZORDER, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_EX_APPWINDOW,
    WS_EX_NOREDIRECTIONBITMAP, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

use crate::companion;
use crate::engine;
use crate::events::{self, UiEvent, WM_APP_REPAINT, WM_APP_SHOW_SETTINGS, WM_APP_TRAY, WM_APP_UI_EVENT};
use crate::island_bridge;
use crate::modules::{circle_search, scrcpy};
use crate::settings::{self, AuraSettings};
use crate::ui::commands_data::TARGET_LANGS;
use crate::ui::d2d::D2d;
use crate::ui::render;
use crate::ui::state::{HitAction, Tab, TextFocus, UiState};
use crate::updater;
use crate::voice;
use crate::MIC_MUTED;

const TIMER_ANIM: usize = 1;
const TIMER_TOAST: usize = 2;
const TIMER_QR_POLL: usize = 3;
const TIMER_VOICE_RESET: usize = 4;
const TIMER_HOME_STATS: usize = 5;
const TIMER_BOOST_SPIN: usize = 6;
const TRAY_ID: u32 = 1;
const MENU_SETTINGS: usize = 1001;
const MENU_MUTE: usize = 1002;
const MENU_QUIT: usize = 1003;

const WM_APP_ASYNC_DONE: u32 = WM_APP_REPAINT + 1;

const MIN_W: f32 = 900.0;
const MIN_H: f32 = 720.0;
const DEFAULT_W: f32 = 900.0;
const DEFAULT_H: f32 = 720.0;

enum AsyncMsg {
    Devices(Result<Vec<nexus_mirror_engine::DeviceInfo>, String>),
    MirrorAction(Result<String, String>),
    UpdateResult(updater::UpdateCheck),
    UpdateProgress(u8),
    UpdateInstallResult(Result<std::path::PathBuf, String>),
    HomeStats(crate::modules::home_tools::SystemStats),
    HomeBoostDone(crate::modules::home_tools::BoostReport),
    HomeCleanDone((u64, u32)),
    FaviconReady(String, Vec<u8>),
}

fn async_queue() -> &'static Mutex<Vec<AsyncMsg>> {
    static Q: OnceLock<Mutex<Vec<AsyncMsg>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

fn post_async(hwnd: isize, msg: AsyncMsg) {
    async_queue()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(msg);
    unsafe {
        let _ = PostMessageW(hwnd as _, WM_APP_ASYNC_DONE, 0, 0);
    }
}

pub fn request_show_window() {
    events::request_show_settings();
}

pub fn hide_to_tray(hwnd: isize) {
    unsafe {
        let _ = ShowWindow(hwnd as _, SW_HIDE);
        let _ = KillTimer(hwnd as _, TIMER_ANIM);
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(250));
        unsafe {
            let _ = windows_sys::Win32::System::Threading::SetProcessWorkingSetSize(
                windows_sys::Win32::System::Threading::GetCurrentProcess(),
                usize::MAX,
                usize::MAX,
            );
        }
    });
}

struct WindowCtx {
    hwnd: isize,
    d2d: D2d,
    st: UiState,
    shared_settings: Arc<Mutex<AuraSettings>>,
    scale: f32,
    win_w: f32,
    win_h: f32,
    tray_added: bool,
    verify_dir: Option<PathBuf>,
}

impl WindowCtx {
    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd as _, std::ptr::null(), 0);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.st.toast = Some(msg.into());
        unsafe {
            let _ = SetTimer(self.hwnd as _, TIMER_TOAST, 2200, None);
        }
        self.invalidate();
    }

    fn sync_anim_timer(&self) {
        unsafe {
            let visible = IsWindowVisible(self.hwnd as _) != 0 && IsIconic(self.hwnd as _) == 0;
            let need_anim = visible
                && (self.st.home_pulse > 0.0
                    || (self.st.tab == Tab::Voice
                        && self.st.settings.module_enabled("voice")
                        && !self.st.mic_muted));
            if need_anim {
                let _ = SetTimer(self.hwnd as _, TIMER_ANIM, 45, None);
            } else {
                let _ = KillTimer(self.hwnd as _, TIMER_ANIM);
            }
            if visible && self.st.tab == Tab::Home {
                let _ = SetTimer(self.hwnd as _, TIMER_HOME_STATS, 1800, None);
            } else {
                let _ = KillTimer(self.hwnd as _, TIMER_HOME_STATS);
            }
        }
    }

    fn refresh_home_stats(&self, include_temp: bool) {
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            let stats = crate::modules::home_tools::collect_system_stats(include_temp);
            post_async(hwnd, AsyncMsg::HomeStats(stats));
        });
    }

    fn ensure_favicons_requested(&mut self) {
        if !self.st.settings.home.quick_links_enabled {
            return;
        }
        let links = self.st.settings.home.quick_links.clone();
        for lk in links {
            let dom = crate::modules::home_tools::extract_domain(&lk.url);
            if dom.is_empty() || self.st.favicon_requested.contains_key(&dom) {
                continue;
            }
            self.st.favicon_requested.insert(dom.clone(), true);
            let hwnd = self.hwnd;
            std::thread::spawn(move || {
                if let Some(bytes) = crate::modules::home_tools::fetch_and_cache_favicon(&dom) {
                    post_async(hwnd, AsyncMsg::FaviconReady(dom, bytes));
                }
            });
        }
    }

    fn apply_dwm_caption(&self) {
        use std::ffi::c_void;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

        #[repr(C)]
        struct AccentPolicy {
            accent_state: u32,
            accent_flags: u32,
            gradient_color: u32,
            animation_id: u32,
        }
        #[repr(C)]
        struct WindowCompositionAttribData {
            attrib: u32,
            pv_data: *mut c_void,
            cb_data: usize,
        }
        type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;

        let dark: i32 = if self.st.theme.is_light { 0 } else { 1 };
        let no_round: i32 = 1; // DWMWCP_DONOTROUND keeps sharp square outer corners.
        let border_none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE removes the OS white outline.
        let no_transitions: i32 = 1; // DWMWA_TRANSITIONS_FORCEDISABLED prevents minimize/restore wallpaper flash.
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.hwnd as _,
                3, // DWMWA_TRANSITIONS_FORCEDISABLED
                &no_transitions as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                self.hwnd as _,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                self.hwnd as _,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &no_round as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                self.hwnd as _,
                34, // DWMWA_BORDER_COLOR
                &border_none as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            );
            // Apply SWCA acrylic blur without frame extension so custom frames keep clean bounds.
            let hmod = LoadLibraryA(c"user32.dll".as_ptr().cast());
            if !hmod.is_null() {
                if let Some(proc_addr) =
                    GetProcAddress(hmod, c"SetWindowCompositionAttribute".as_ptr().cast())
                {
                    let set_wca: SetWcaFn = std::mem::transmute::<_, SetWcaFn>(proc_addr);
                    let mut policy = AccentPolicy {
                        accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
                        accent_flags: 0,
                        gradient_color: self.st.theme.swca_gradient_color(),
                        animation_id: 0,
                    };
                    let mut data = WindowCompositionAttribData {
                        attrib: 19, // WCA_ACCENT_POLICY
                        pv_data: &mut policy as *mut _ as *mut c_void,
                        cb_data: std::mem::size_of::<AccentPolicy>(),
                    };
                    let _ = set_wca(self.hwnd as _, &mut data);
                }
            }
        }
    }

    fn persist_settings(&mut self) {
        let mut s = self.st.settings.clone();
        if let Ok(cur) = self.shared_settings.lock() {
            s.preserve_companion_secrets(&cur);
        }
        settings::save_settings(&mut s);
        *self.shared_settings.lock().unwrap() = s.clone();
        self.st.settings = s.clone();
        voice::set_listening_allowed(s.module_should_run_now("voice"));
        engine::wake_voice_engine();
        circle_search::sync_with_settings(&s, true);
        scrcpy::sync_with_settings(&s);
        let _ = crate::trackpad::push_udp_to_phone("{\"type\":\"status_sync\"}");
        let cs = circle_search::get_circle_search_status();
        self.st.cs_registered = cs.hotkey_registered;
        self.st.cs_hotkey_err = cs.hotkey_error;
        self.st.refresh_theme();
        self.apply_dwm_caption();
        self.sync_anim_timer();
    }

    fn refresh_devices(&mut self) {
        if !self.st.settings.module_enabled("scrcpy") || self.st.mirror_checking {
            return;
        }
        self.st.mirror_checking = true;
        let hwnd = self.hwnd;
        crate::runtime::spawn(async move {
            let res = scrcpy::sc_devices().await;
            post_async(hwnd, AsyncMsg::Devices(res));
        });
    }

    fn save_and_live_update_mirror(&mut self) {
        scrcpy::sc_save_prefs(self.st.mirror_prefs.to_json());
        if scrcpy::sc_active() {
            let opts = self.st.mirror_prefs.to_opts(None);
            let hwnd = self.hwnd;
            crate::runtime::spawn(async move {
                let res = scrcpy::sc_live_update(opts)
                    .await
                    .map(|_| "Updated stream".to_string());
                post_async(hwnd, AsyncMsg::MirrorAction(res));
            });
        }
    }

    fn handle_show_from_tray(&mut self) {
        let first_unlock = !settings::is_boot_unlocked();
        settings::unlock_boot();
        if first_unlock {
            let cur = self.shared_settings.lock().unwrap().clone();
            voice::set_listening_allowed(cur.module_should_run_now("voice"));
            engine::wake_voice_engine();
            circle_search::sync_with_settings(&cur, true);
            scrcpy::sync_with_settings(&cur);
        }
        self.st.settings = self.shared_settings.lock().unwrap().clone();
        self.st.mic_muted = MIC_MUTED.load(Ordering::SeqCst);
        self.st.mirror_running = scrcpy::sc_active();
        self.st.refresh_theme();
        self.apply_dwm_caption();
        unsafe {
            ShowWindow(self.hwnd as _, SW_SHOW);
            if IsIconic(self.hwnd as _) != 0 {
                ShowWindow(self.hwnd as _, SW_RESTORE);
            }
            SetForegroundWindow(self.hwnd as _);
        }
        self.sync_anim_timer();
        if self.st.tab == Tab::Home {
            self.refresh_home_stats(true);
            self.ensure_favicons_requested();
        }
        self.d2d.set_scale(self.scale);
        render::draw(&mut self.d2d, &mut self.st, self.win_w, self.win_h);
        self.invalidate();
    }

    fn handle_hit(&mut self, action: HitAction) {
        match action {
            HitAction::Nav(tab) => {
                if self.st.tab != tab {
                    self.st.tab = tab;
                    self.st.scroll_y = 0.0;
                    self.st.focus = TextFocus::None;
                    self.st.recording_hotkey = false;
                    self.st.home_show_shortcut_modal = false;
                    self.st.home_show_link_modal = false;
                }
                if tab == Tab::Home {
                    self.refresh_home_stats(true);
                    self.ensure_favicons_requested();
                } else if tab == Tab::Voice {
                    self.st.home_pulse = 1.0;
                } else if tab == Tab::Scrcpy {
                    self.st.mirror_running = scrcpy::sc_active();
                    self.refresh_devices();
                }
                self.sync_anim_timer();
            }
            HitAction::WinMinimize => unsafe {
                ShowWindow(self.hwnd as _, SW_MINIMIZE);
            },
            HitAction::WinClose => hide_to_tray(self.hwnd),
            HitAction::HomeBoost => {
                if !self.st.home_boosting {
                    self.st.home_boosting = true;
                    self.st.home_boost_spin = 0.0;
                    self.st.home_boost_start = Some(Instant::now());
                    self.st.home_boost_from_ram = self.st.sys_stats.ram_pct;
                    self.st.home_boost_to_ram = self.st.sys_stats.ram_pct;
                    self.st.home_boost_note.clear();
                    unsafe {
                        let _ = SetTimer(self.hwnd as _, TIMER_BOOST_SPIN, 16, None);
                    }
                    let hwnd = self.hwnd;
                    std::thread::spawn(move || {
                        let rep = crate::modules::home_tools::boost_system();
                        post_async(hwnd, AsyncMsg::HomeBoostDone(rep));
                    });
                }
            }
            HitAction::HomeCleanDisk => {
                self.st.home_disk_note = "Scanning temporary files…".to_string();
                let hwnd = self.hwnd;
                std::thread::spawn(move || {
                    let res = crate::modules::home_tools::clean_temp_files();
                    post_async(hwnd, AsyncMsg::HomeCleanDone(res));
                });
            }
            HitAction::HomeStorageCheckup => {
                let stats = crate::modules::home_tools::collect_system_stats(true);
                let free = (stats.disk_total_gb - stats.disk_used_gb).max(0.0);
                self.st.home_storage_note = format!("C: {:.1} GB free · Healthy", free);
                self.st.sys_stats = stats;
                self.show_toast(format!("Drive C: healthy · {:.1} GB free", free));
            }
            HitAction::HomeToggleToolbar => {
                let next = !self.st.settings.circle_search.on_screen_trigger;
                self.st.settings.circle_search.on_screen_trigger = next;
                if !next {
                    self.st.settings.home.toolbar_auto_hide = false;
                }
                self.persist_settings();
            }
            HitAction::HomeToggleAutoHide => {
                self.st.settings.home.toolbar_auto_hide =
                    !self.st.settings.home.toolbar_auto_hide;
                self.persist_settings();
            }
            HitAction::HomeLaunchShortcut(id) => {
                if id == "bing" {
                    crate::modules::home_tools::open_quick_link_in(
                        "https://www.bing.com/translator",
                        &self.st.settings.home.browser,
                    );
                } else {
                    crate::modules::home_tools::launch_shortcut(&id);
                }
            }
            HitAction::HomeRemoveShortcut(id) => {
                self.st.settings.home.shortcuts.retain(|x| x != &id);
                self.persist_settings();
            }
            HitAction::HomeOpenAddShortcut => {
                self.st.home_show_shortcut_modal = true;
                self.st.home_show_link_modal = false;
            }
            HitAction::HomeAddShortcut(id) => {
                if self.st.settings.home.shortcuts.len() < crate::modules::home_tools::MAX_SHORTCUTS
                    && !self.st.settings.home.shortcuts.contains(&id)
                {
                    self.st.settings.home.shortcuts.push(id);
                    self.persist_settings();
                }
                self.st.home_show_shortcut_modal = false;
            }
            HitAction::HomeToggleQuickLinks => {
                self.st.settings.home.quick_links_enabled =
                    !self.st.settings.home.quick_links_enabled;
                self.persist_settings();
                self.ensure_favicons_requested();
            }
            HitAction::HomeCycleBrowser => {
                self.show_browser_dropdown();
            }
            HitAction::HomeOpenAddLink => {
                if self.st.settings.home.quick_links.len() < crate::modules::home_tools::MAX_QUICK_LINKS {
                    self.st.link_label_in.clear();
                    self.st.link_url_in.clear();
                    self.st.home_show_link_modal = true;
                    self.st.home_show_shortcut_modal = false;
                    self.st.focus = TextFocus::LinkLabel;
                }
            }
            HitAction::HomeSaveLink => {
                if let Some(url) = crate::modules::home_tools::normalize_quick_url(&self.st.link_url_in) {
                    let dom = crate::modules::home_tools::extract_domain(&url);
                    let lbl = if self.st.link_label_in.trim().is_empty() {
                        dom.clone()
                    } else {
                        self.st.link_label_in.trim().chars().take(24).collect()
                    };
                    if self.st.settings.home.quick_links.len() < crate::modules::home_tools::MAX_QUICK_LINKS {
                        self.st.settings.home.quick_links.push(crate::settings::QuickLink {
                            label: lbl,
                            url,
                        });
                        self.st.settings.home.quick_links_enabled = true;
                        self.persist_settings();
                        self.ensure_favicons_requested();
                    }
                    self.st.home_show_link_modal = false;
                    self.st.focus = TextFocus::None;
                } else {
                    self.show_toast("Enter a valid http(s) URL");
                }
            }
            HitAction::HomeOpenLink(url) => {
                crate::modules::home_tools::open_quick_link_in(&url, &self.st.settings.home.browser);
            }
            HitAction::HomeRemoveLink(idx) => {
                if idx < self.st.settings.home.quick_links.len() {
                    self.st.settings.home.quick_links.remove(idx);
                    self.persist_settings();
                }
            }
            HitAction::HomeCloseModal => {
                self.st.home_show_shortcut_modal = false;
                self.st.home_show_link_modal = false;
                self.st.focus = TextFocus::None;
            }
            HitAction::FocusInput(f) => {
                self.st.focus = f;
                self.st.recording_hotkey = false;
            }
            HitAction::ClearCmdSearch => {
                self.st.cmd_search.clear();
                self.st.focus = TextFocus::CmdSearch;
            }
            HitAction::ToggleMicMute => {
                let next = !MIC_MUTED.load(Ordering::SeqCst);
                MIC_MUTED.store(next, Ordering::SeqCst);
                self.st.mic_muted = next;
                events::emit_mic_mute(next);
                self.sync_anim_timer();
            }
            HitAction::ClearVoiceLog => {
                self.st.voice_log = format!(
                    "Cleared · say \"{}\" to begin…",
                    self.st.default_wake_phrase()
                );
            }
            HitAction::ToggleModule(key) => {
                let cur = self.st.settings.module_enabled(key);
                self.st
                    .settings
                    .modules
                    .entry(key.to_string())
                    .or_default()
                    .enabled = !cur;
                self.persist_settings();
                if key == "scrcpy" && !cur {
                    self.refresh_devices();
                }
            }
            HitAction::SetWakeWord(w) => {
                self.st.settings.wake_word = w.to_string();
                if self.st.voice_log.starts_with("Say \"")
                    || self.st.voice_log.starts_with("Cleared · say \"")
                {
                    let phrase = self.st.default_wake_phrase();
                    self.st.voice_log = format!("Say \"{phrase}\" followed by a command…");
                }
                self.persist_settings();
            }
            HitAction::ToggleVoiceAnim => {
                self.st.settings.voice_animations = !self.st.settings.voice_animations;
                self.persist_settings();
            }
            HitAction::ToggleShowOnIsland => {
                let want = !self.st.settings.show_on_island;
                if want && !island_bridge::is_inex_island_installed() {
                    self.show_toast("Inex Island is not installed");
                    return;
                }
                if want {
                    self.st.settings.island_animations = true;
                }
                self.st.settings.show_on_island = want;
                self.persist_settings();
            }
            HitAction::LaunchCircleSearch => {
                if !self.st.settings.module_enabled("search") {
                    self.show_toast("Enable Circle to Search first");
                    return;
                }
                let _ = circle_search::trigger_circle_search();
            }
            HitAction::ToggleCsPill => {
                self.st.settings.circle_search.on_screen_trigger =
                    !self.st.settings.circle_search.on_screen_trigger;
                self.persist_settings();
            }
            HitAction::StartHotkeyRecord => {
                self.st.recording_hotkey = !self.st.recording_hotkey;
                self.st.focus = TextFocus::None;
            }
            HitAction::SetCsAction(a) => {
                self.st.settings.circle_search.default_action = a.to_string();
                self.persist_settings();
            }
            HitAction::CycleCsLang => {
                let idx = TARGET_LANGS
                    .iter()
                    .position(|(c, _)| *c == self.st.settings.circle_search.target_lang)
                    .unwrap_or(0);
                self.st.settings.circle_search.target_lang =
                    TARGET_LANGS[(idx + 1) % TARGET_LANGS.len()].0.to_string();
                self.persist_settings();
            }
            HitAction::SetCsTranslateMode(m) => {
                self.st.settings.circle_search.translate_mode = m.to_string();
                self.persist_settings();
            }
            HitAction::ToggleCompanionQr => {
                if self.st.comp_qr.is_some() {
                    self.st.comp_qr = None;
                } else {
                    let mut s = self.shared_settings.lock().unwrap();
                    if let Some(m) = companion::generate_pairing_qr_matrix(&mut s) {
                        self.st.comp_qr = Some(m);
                        self.st.settings = s.clone();
                    }
                }
            }
            HitAction::UnpairCompanion => {
                {
                    let mut s = self.shared_settings.lock().unwrap();
                    companion::revoke(&mut s);
                    self.st.settings = s.clone();
                }
                self.st.comp_qr = None;
                self.st.phone_wp_bmp = None;
                self.st.phone_wp_dirty = true;
                self.show_toast("Phone unpaired");
            }
            HitAction::ToggleCompTrackpad => {
                self.st.settings.companion.touchpad = !self.st.settings.companion.touchpad;
                self.persist_settings();
            }
            HitAction::ToggleCompKeyboard => {
                self.st.settings.companion.keyboard_relay =
                    !self.st.settings.companion.keyboard_relay;
                self.persist_settings();
            }
            HitAction::SensitivitySlider(track) => {
                self.st.dragging_sens = true;
                self.update_sens_from_x(self.st.mx, track);
                unsafe {
                    SetCapture(self.hwnd as _);
                }
            }
            HitAction::ToggleCompRemoteTerminal => {
                if self.st.settings.companion.remote_terminal {
                    self.st.settings.companion.remote_terminal = false;
                    self.persist_settings();
                } else {
                    self.st.show_term_modal = true;
                    self.st.term_modal_ack = false;
                }
            }
            HitAction::ToggleCompIsland => {
                let want = !self.st.settings.companion.island_animation;
                if want && !island_bridge::is_inex_island_installed() {
                    self.show_toast("Inex Island is not installed");
                    return;
                }
                self.st.settings.companion.island_animation = want;
                self.persist_settings();
            }
            HitAction::TermModalAck => {
                self.st.term_modal_ack = !self.st.term_modal_ack;
            }
            HitAction::TermModalCancel => {
                self.st.show_term_modal = false;
                self.st.term_modal_ack = false;
            }
            HitAction::TermModalGrant => {
                if self.st.term_modal_ack {
                    self.st.show_term_modal = false;
                    self.st.term_modal_ack = false;
                    self.st.settings.companion.remote_terminal = true;
                    self.persist_settings();
                    self.show_toast("Remote Terminal enabled");
                }
            }
            HitAction::MirrorRefresh => self.refresh_devices(),
            HitAction::MirrorRemoveDevice(serial) => {
                let hwnd = self.hwnd;
                crate::runtime::spawn(async move {
                    let res = scrcpy::sc_remove_device(serial)
                        .await
                        .map(|_| "Device removed".to_string());
                    post_async(hwnd, AsyncMsg::MirrorAction(res));
                });
            }
            HitAction::MirrorQrToggle => {
                if self.st.mirror_qr.is_some() {
                    scrcpy::sc_qr_cancel();
                    self.st.mirror_qr = None;
                    self.st.mirror_qr_state = "idle".to_string();
                    self.st.mirror_qr_msg.clear();
                    unsafe {
                        let _ = KillTimer(self.hwnd as _, TIMER_QR_POLL);
                    }
                } else {
                    if !self.st.settings.module_enabled("scrcpy") {
                        self.show_toast("Enable Screen Mirror first");
                        return;
                    }
                    match scrcpy::sc_qr_start_matrix() {
                        Ok(m) => {
                            self.st.mirror_qr = Some(m);
                            self.st.mirror_qr_state = "waiting".to_string();
                            self.st.mirror_qr_msg = "Scan the QR code on your phone".to_string();
                            unsafe {
                                let _ = SetTimer(self.hwnd as _, TIMER_QR_POLL, 600, None);
                            }
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
            }
            HitAction::MirrorConnectIp => {
                if !self.st.settings.module_enabled("scrcpy") {
                    self.show_toast("Enable Screen Mirror first");
                    return;
                }
                let ip = self.st.mirror_ip.trim().to_string();
                let port: u16 = self.st.mirror_port.trim().parse().unwrap_or(5555);
                let hwnd = self.hwnd;
                self.st.mirror_status = format!("Connecting to {ip}:{port}…");
                crate::runtime::spawn(async move {
                    let res = scrcpy::sc_connect(ip, port).await;
                    post_async(hwnd, AsyncMsg::MirrorAction(res));
                });
            }
            HitAction::MirrorMakePermanent(serial) => {
                let hwnd = self.hwnd;
                crate::runtime::spawn(async move {
                    let res = scrcpy::sc_make_permanent(serial)
                        .await
                        .map(|c| format!("Saved {}:{}", c.ip, c.port));
                    post_async(hwnd, AsyncMsg::MirrorAction(res));
                });
            }
            HitAction::MirrorStartStop => {
                if scrcpy::sc_active() {
                    scrcpy::sc_stop();
                    self.st.mirror_running = false;
                    self.st.mirror_status = "Not running".to_string();
                } else if !self.st.settings.module_enabled("scrcpy") {
                    self.show_toast("Enable Screen Mirror first");
                    return;
                } else {
                    let serial = preferred_mirror_serial(&self.st.mirror_devices);
                    let opts = self.st.mirror_prefs.to_opts(serial);
                    let hwnd = self.hwnd;
                    self.st.mirror_status = "Starting mirror…".to_string();
                    crate::runtime::spawn(async move {
                        let res = scrcpy::sc_start(opts).await;
                        post_async(hwnd, AsyncMsg::MirrorAction(res));
                    });
                }
            }
            HitAction::MirrorSetRes(v) => {
                self.st.mirror_prefs.max_size = v;
                self.save_and_live_update_mirror();
            }
            HitAction::MirrorSetBitrate(v) => {
                self.st.mirror_prefs.bitrate_mbps = v;
                self.save_and_live_update_mirror();
            }
            HitAction::MirrorSetFps(v) => {
                self.st.mirror_prefs.max_fps = v;
                self.save_and_live_update_mirror();
            }
            HitAction::MirrorToggleScreenOff => {
                self.st.mirror_prefs.turn_screen_off = !self.st.mirror_prefs.turn_screen_off;
                self.save_and_live_update_mirror();
            }
            HitAction::MirrorToggleAudio => {
                self.st.mirror_prefs.audio_enabled = !self.st.mirror_prefs.audio_enabled;
                self.save_and_live_update_mirror();
            }
            HitAction::MirrorSetAudioBuf(v) => {
                self.st.mirror_prefs.audio_buffer_ms = v;
                self.save_and_live_update_mirror();
            }
            HitAction::MirrorSetAudioCodec(c) => {
                self.st.mirror_prefs.audio_codec = c.to_string();
                self.save_and_live_update_mirror();
            }
            HitAction::MirrorToggleAudioDup => {
                self.st.mirror_prefs.audio_dup = !self.st.mirror_prefs.audio_dup;
                self.save_and_live_update_mirror();
            }
            HitAction::ToggleStartup => {
                self.st.settings.launch_at_login = !self.st.settings.launch_at_login;
                self.persist_settings();
            }
            HitAction::ToggleAutoUpdater => {
                self.st.settings.auto_updater = !self.st.settings.auto_updater;
                self.persist_settings();
            }
            HitAction::SetThemeMode(mode) => {
                self.st.settings.theme_mode = mode.to_string();
                self.persist_settings();
            }
            HitAction::ToggleSysIsland => {
                let want = !self.st.settings.island_animations;
                if want && !island_bridge::is_inex_island_installed() {
                    self.show_toast("Inex Island is not installed");
                    return;
                }
                self.st.settings.island_animations = want;
                if !want {
                    self.st.settings.show_on_island = false;
                }
                self.persist_settings();
            }
            HitAction::ResetApp => {
                let armed_fresh = self
                    .st
                    .reset_armed_at
                    .map(|t| t.elapsed() < Duration::from_secs(4))
                    .unwrap_or(false);
                if self.st.reset_armed && armed_fresh {
                    self.st.reset_armed = false;
                    self.st.reset_armed_at = None;
                    let def = AuraSettings {
                        theme_mode: self.st.settings.theme_mode.clone(),
                        ..Default::default()
                    };
                    self.st.settings = def;
                    self.persist_settings();
                    self.show_toast("Settings reset to defaults");
                } else {
                    self.st.reset_armed = true;
                    self.st.reset_armed_at = Some(Instant::now());
                }
            }
            HitAction::CheckUpdates => {
                if self.st.update_checking || self.st.update_downloading {
                    return;
                }
                if self.st.update_available.is_some() {
                    if let Some(info) = self.st.update_info.clone().filter(|u| u.asset_url.is_some()) {
                        self.st.update_downloading = true;
                        self.st.update_progress = 0;
                        self.st.update_status =
                            format!("Downloading Nexus v{} installer…", info.latest_version);
                        let hwnd = self.hwnd;
                        std::thread::spawn(move || {
                            let res = updater::download_and_launch_installer(&info, |pct| {
                                post_async(hwnd, AsyncMsg::UpdateProgress(pct));
                            });
                            post_async(hwnd, AsyncMsg::UpdateInstallResult(res));
                        });
                        return;
                    }
                    if let Some(url) = self.st.update_release_url.clone() {
                        if crate::safety::url_allowed(&url) {
                            let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
                            return;
                        }
                    }
                }
                self.st.update_checking = true;
                self.st.update_status = "Checking GitHub Releases…".to_string();
                let hwnd = self.hwnd;
                std::thread::spawn(move || {
                    let res = updater::check_latest_release();
                    post_async(hwnd, AsyncMsg::UpdateResult(res));
                });
            }
            HitAction::OpenUrl(url) => {
                if crate::safety::url_allowed(url) {
                    let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
                }
            }
        }
        self.invalidate();
    }

    fn update_sens_from_x(&mut self, mx: f32, track: crate::ui::state::Rect) {
        if track.w <= 1.0 {
            return;
        }
        let f = ((mx - track.x) / track.w).clamp(0.0, 1.0);
        let val = ((0.5 + f * 2.0) * 10.0).round() / 10.0;
        self.st.settings.companion.sensitivity = val;
        self.invalidate();
    }

    fn focused_text(&self) -> String {
        match self.st.focus {
            TextFocus::CmdSearch => self.st.cmd_search.clone(),
            TextFocus::MirrorIp => self.st.mirror_ip.clone(),
            TextFocus::MirrorPort => self.st.mirror_port.clone(),
            TextFocus::LinkLabel => self.st.link_label_in.clone(),
            TextFocus::LinkUrl => self.st.link_url_in.clone(),
            TextFocus::None => String::new(),
        }
    }

    fn clear_focused(&mut self) {
        match self.st.focus {
            TextFocus::CmdSearch => self.st.cmd_search.clear(),
            TextFocus::MirrorIp => self.st.mirror_ip.clear(),
            TextFocus::MirrorPort => self.st.mirror_port.clear(),
            TextFocus::LinkLabel => self.st.link_label_in.clear(),
            TextFocus::LinkUrl => self.st.link_url_in.clear(),
            TextFocus::None => return,
        }
        self.invalidate();
    }

    fn copy_focused(&self) {
        let text = self.focused_text();
        if text.is_empty() {
            return;
        }
        write_clipboard_text(self.hwnd as HWND, &text);
    }

    fn paste_into_focused(&mut self) {
        let Some(raw) = read_clipboard_text(self.hwnd as HWND) else {
            return;
        };
        let cleaned: String = raw
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_string();
        if cleaned.is_empty() {
            return;
        }
        match self.st.focus {
            TextFocus::CmdSearch => {
                self.st.cmd_search.push_str(&cleaned);
            }
            TextFocus::MirrorIp => {
                for ch in cleaned.chars() {
                    if (ch.is_ascii_digit() || ch == '.' || ch == ':' || ch == '-' || ch.is_ascii_alphabetic())
                        && self.st.mirror_ip.len() < 42
                    {
                        self.st.mirror_ip.push(ch);
                    }
                }
            }
            TextFocus::MirrorPort => {
                for ch in cleaned.chars() {
                    if ch.is_ascii_digit() && self.st.mirror_port.len() < 5 {
                        self.st.mirror_port.push(ch);
                    }
                }
            }
            TextFocus::LinkLabel => {
                for ch in cleaned.chars() {
                    if self.st.link_label_in.chars().count() < 24 {
                        self.st.link_label_in.push(ch);
                    }
                }
            }
            TextFocus::LinkUrl => {
                for ch in cleaned.chars().filter(|c| !c.is_whitespace()) {
                    if self.st.link_url_in.len() < 240 {
                        self.st.link_url_in.push(ch);
                    }
                }
            }
            TextFocus::None => return,
        }
        self.invalidate();
    }

    fn show_browser_dropdown(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MF_CHECKED, MF_UNCHECKED};
        let installed = crate::modules::smart_search::detect_installed_browsers();
        let mut opts: Vec<(String, String)> = vec![(String::new(), "Default".to_string())];
        for b in installed {
            opts.push((b.id.to_string(), b.label.to_string()));
        }
        let cur = self.st.settings.home.browser.clone();
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            for (i, (id, lbl)) in opts.iter().enumerate() {
                let fl = MF_STRING | if *id == cur { MF_CHECKED } else { MF_UNCHECKED };
                AppendMenuW(menu, fl, 4000 + i, to_wide(lbl).as_ptr());
            }
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd as _);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.hwnd as _,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            if cmd >= 4000 {
                let idx = (cmd - 4000) as usize;
                if let Some((picked, _)) = opts.get(idx) {
                    self.st.settings.home.browser = picked.clone();
                    self.persist_settings();
                }
            }
        }
    }

    fn show_input_context_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            const CMD_PASTE: usize = 3001;
            const CMD_COPY: usize = 3002;
            const CMD_CLEAR: usize = 3003;
            AppendMenuW(menu, MF_STRING, CMD_PASTE, to_wide("Paste").as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_COPY, to_wide("Copy").as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_CLEAR, to_wide("Clear").as_ptr());
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd as _);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.hwnd as _,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            match cmd as usize {
                CMD_PASTE => self.paste_into_focused(),
                CMD_COPY => self.copy_focused(),
                CMD_CLEAR => self.clear_focused(),
                _ => {}
            }
        }
    }

    fn handle_char(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        match self.st.focus {
            TextFocus::CmdSearch => {
                self.st.cmd_search.push(ch);
                self.invalidate();
            }
            TextFocus::MirrorIp => {
                if (ch.is_ascii_digit() || ch == '.' || ch == ':' || ch == '-' || ch.is_ascii_alphabetic())
                    && self.st.mirror_ip.len() < 42
                {
                    self.st.mirror_ip.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::MirrorPort => {
                if ch.is_ascii_digit() && self.st.mirror_port.len() < 5 {
                    self.st.mirror_port.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::LinkLabel => {
                if self.st.link_label_in.len() < 24 {
                    self.st.link_label_in.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::LinkUrl => {
                if self.st.link_url_in.len() < 160 && !ch.is_whitespace() {
                    self.st.link_url_in.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::None => {}
        }
    }

    fn handle_keydown(&mut self, vk: u16) {
        unsafe {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let alt = GetKeyState(VK_MENU as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;

            if self.st.recording_hotkey {
                if vk == VK_ESCAPE {
                    self.st.recording_hotkey = false;
                    self.invalidate();
                    return;
                }
                if matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU | 0x5B | 0x5C) {
                    return;
                }
                let mut parts: Vec<String> = Vec::new();
                if ctrl { parts.push("Ctrl".to_string()); }
                if alt { parts.push("Alt".to_string()); }
                if shift { parts.push("Shift".to_string()); }
                let key_name = match vk {
                    0x20 => Some("Space".to_string()),
                    0x41..=0x5A => Some(((vk as u8) as char).to_string()),
                    0x30..=0x39 => Some(((vk as u8) as char).to_string()),
                    0x70..=0x7B => Some(format!("F{}", vk - 0x6F)),
                    _ => None,
                };
                if let Some(kn) = key_name {
                    parts.push(kn);
                    self.st.settings.circle_search.hotkey = parts.join("+");
                    self.st.recording_hotkey = false;
                    self.persist_settings();
                    self.invalidate();
                }
                return;
            }

            if ctrl && vk == b'F' as u16 && self.st.tab == Tab::Commands {
                self.st.focus = TextFocus::CmdSearch;
                self.invalidate();
                return;
            }
            if ctrl && vk == b'V' as u16 && self.st.focus != TextFocus::None {
                self.paste_into_focused();
                return;
            }
            if ctrl && vk == b'C' as u16 && self.st.focus != TextFocus::None {
                self.copy_focused();
                return;
            }
            if ctrl && vk == b'X' as u16 && self.st.focus != TextFocus::None {
                self.copy_focused();
                self.clear_focused();
                return;
            }
            if ctrl && vk == b'A' as u16 && self.st.focus != TextFocus::None {
                // Keep simple full-buffer UX: pressing Ctrl+A then Backspace/Ctrl+V replaces cleanly.
                self.clear_focused();
                return;
            }
            if vk == VK_ESCAPE {
                if self.st.show_term_modal {
                    self.st.show_term_modal = false;
                } else if self.st.home_show_shortcut_modal || self.st.home_show_link_modal {
                    self.st.home_show_shortcut_modal = false;
                    self.st.home_show_link_modal = false;
                    self.st.focus = TextFocus::None;
                } else if self.st.focus == TextFocus::CmdSearch && !self.st.cmd_search.is_empty() {
                    self.st.cmd_search.clear();
                } else {
                    self.st.focus = TextFocus::None;
                }
                self.invalidate();
                return;
            }
            if vk == VK_BACK {
                match self.st.focus {
                    TextFocus::CmdSearch => {
                        self.st.cmd_search.pop();
                        self.invalidate();
                    }
                    TextFocus::MirrorIp => {
                        self.st.mirror_ip.pop();
                        self.invalidate();
                    }
                    TextFocus::MirrorPort => {
                        self.st.mirror_port.pop();
                        self.invalidate();
                    }
                    TextFocus::LinkLabel => {
                        self.st.link_label_in.pop();
                        self.invalidate();
                    }
                    TextFocus::LinkUrl => {
                        self.st.link_url_in.pop();
                        self.invalidate();
                    }
                    TextFocus::None => {}
                }
            }
            if vk == VK_RETURN {
                if matches!(self.st.focus, TextFocus::MirrorIp | TextFocus::MirrorPort) {
                    self.handle_hit(HitAction::MirrorConnectIp);
                } else if matches!(self.st.focus, TextFocus::LinkLabel | TextFocus::LinkUrl) {
                    self.handle_hit(HitAction::HomeSaveLink);
                }
            }
        }
    }

    fn drain_events(&mut self) {
        for ev in events::drain() {
            match ev {
                UiEvent::Voice { text, status, .. } => {
                    self.st.voice_status = status.clone();
                    self.st.voice_log = text;
                    unsafe {
                        if status == "Completed" || status == "Unknown" {
                            let _ = SetTimer(self.hwnd as _, TIMER_VOICE_RESET, 4000, None);
                        } else {
                            let _ = KillTimer(self.hwnd as _, TIMER_VOICE_RESET);
                        }
                    }
                }
                UiEvent::MicMuteChanged(muted) => {
                    self.st.mic_muted = muted;
                    self.sync_anim_timer();
                }
                UiEvent::CompanionPairingChanged => {
                    self.st.settings = self.shared_settings.lock().unwrap().clone();
                    if self.st.settings.companion.auth_token.is_some() {
                        self.st.comp_qr = None;
                    }
                    self.st.phone_wp_dirty = true;
                }
                UiEvent::ScrcpyStopped => {
                    self.st.mirror_running = false;
                    self.st.mirror_status = "Not running".to_string();
                }
                UiEvent::UpdateAvailable(info) => {
                    let ver = info.latest_version.clone();
                    self.st.update_available = Some(ver.clone());
                    self.st.update_release_url = Some(info.release_url.clone());
                    self.st.update_info = Some(*info);
                    self.st.update_status = format!("Update available: v{ver}");
                    self.show_toast(format!("Update v{ver} available — open About to install"));
                }
                UiEvent::TriggerCircleSearch => {
                    let _ = circle_search::trigger_circle_search();
                }
            }
        }
        self.invalidate();
    }

    fn drain_async(&mut self) {
        let msgs: Vec<AsyncMsg> = async_queue()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect();
        for m in msgs {
            match m {
                AsyncMsg::Devices(res) => {
                    self.st.mirror_checking = false;
                    match res {
                        Ok(devs) => {
                            self.st.mirror_devices = devs;
                            if self.st.mirror_devices.is_empty() && !self.st.mirror_running {
                                self.st.mirror_status = "No USB or Wi-Fi ADB device connected".to_string();
                            }
                        }
                        Err(e) => {
                            self.st.mirror_status = e;
                        }
                    }
                }
                AsyncMsg::MirrorAction(res) => {
                    self.st.mirror_running = scrcpy::sc_active();
                    match res {
                        Ok(msg) if msg == "cancelled" => {}
                        Ok(msg) => {
                            self.st.mirror_status = if self.st.mirror_running {
                                "Mirroring active".to_string()
                            } else {
                                msg.clone()
                            };
                            self.show_toast(msg);
                        }
                        Err(e) => {
                            self.st.mirror_status = e.clone();
                            self.show_toast(e);
                        }
                    }
                    self.refresh_devices();
                }
                AsyncMsg::UpdateResult(u) => {
                    self.st.update_checking = false;
                    if let Some(err) = u.error {
                        self.st.update_status = format!("Update check failed: {err}");
                    } else if u.available {
                        self.st.update_available = Some(u.latest_version.clone());
                        self.st.update_release_url = Some(u.release_url.clone());
                        self.st.update_status = format!("Update available: v{}", u.latest_version);
                        self.st.update_info = Some(u);
                    } else {
                        self.st.update_available = None;
                        self.st.update_info = None;
                        self.st.update_release_url = None;
                        self.st.update_status = format!("Up to date (v{})", u.current_version);
                    }
                }
                AsyncMsg::UpdateProgress(pct) => {
                    self.st.update_progress = pct;
                    self.st.update_status = format!("Downloading update… {pct}%");
                }
                AsyncMsg::UpdateInstallResult(res) => {
                    self.st.update_downloading = false;
                    match res {
                        Ok(_) => {
                            self.st.update_status = "Installer launched — closing Nexus…".to_string();
                            scrcpy::sc_stop();
                            self.remove_tray_icon();
                            unsafe {
                                DestroyWindow(self.hwnd as _);
                                PostQuitMessage(0);
                            }
                        }
                        Err(err) => {
                            self.st.update_status = format!("Update failed: {err}");
                            self.show_toast("Update failed — see About for details");
                        }
                    }
                }
                AsyncMsg::HomeStats(s) => {
                    self.st.sys_stats = s;
                }
                AsyncMsg::HomeBoostDone(rep) => {
                    self.st.home_boost_to_ram = rep.new_ram_pct;
                    let from = self.st.home_boost_from_ram;
                    let freed = crate::modules::home_tools::format_bytes_short(rep.freed_bytes);
                    self.st.home_boost_note = format!(
                        "Boosted · RAM {}% → {}% · {} freed · {} procs trimmed",
                        from, rep.new_ram_pct, freed, rep.trimmed_procs
                    );
                    self.st.sys_stats.ram_pct = rep.new_ram_pct;
                    self.refresh_home_stats(true);
                }
                AsyncMsg::HomeCleanDone((bytes, files)) => {
                    self.refresh_home_stats(true);
                    let freed = crate::modules::home_tools::format_bytes_short(bytes);
                    let note = if files > 0 {
                        format!("Cleaned {freed} ({files} files)")
                    } else {
                        "Already clean · 0 MB removable".to_string()
                    };
                    self.st.home_disk_note = note.clone();
                    self.show_toast(note);
                }
                AsyncMsg::FaviconReady(dom, bytes) => {
                    let bmp = self.d2d.decode_bitmap(&bytes, 32, 32);
                    self.st.favicon_bmps.insert(dom, bmp);
                }
            }
        }
        self.invalidate();
    }

    fn show_tray_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let s1 = to_wide("Nexus Settings");
            let mute_lbl = if MIC_MUTED.load(Ordering::SeqCst) {
                "Unmute Microphone (Muted)"
            } else {
                "Mute Microphone"
            };
            let s2 = to_wide(mute_lbl);
            let s3 = to_wide("Quit Nexus");
            AppendMenuW(menu, MF_STRING, MENU_SETTINGS, s1.as_ptr());
            AppendMenuW(menu, MF_STRING, MENU_MUTE, s2.as_ptr());
            AppendMenuW(menu, MF_STRING, MENU_QUIT, s3.as_ptr());

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd as _);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.hwnd as _,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            match cmd as usize {
                MENU_SETTINGS => self.handle_show_from_tray(),
                MENU_MUTE => self.handle_hit(HitAction::ToggleMicMute),
                MENU_QUIT => {
                    scrcpy::sc_stop();
                    self.remove_tray_icon();
                    DestroyWindow(self.hwnd as _);
                    PostQuitMessage(0);
                }
                _ => {}
            }
        }
    }

    fn add_tray_icon(&mut self) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd as _;
            nid.uID = TRAY_ID;
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            nid.uCallbackMessage = WM_APP_TRAY;
            let icon = load_app_icon(16);
            nid.hIcon = icon;
            let tip = to_wide("Nexus - Ambient Voice Automation");
            let copy_len = tip.len().min(nid.szTip.len());
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
            if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
                self.tray_added = true;
            }
        }
    }

    fn remove_tray_icon(&mut self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd as _;
            nid.uID = TRAY_ID;
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
        self.tray_added = false;
    }

    fn capture_bmp(&mut self, path: &std::path::Path) -> bool {
        unsafe {
            let hwnd = self.hwnd as HWND;
            let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(hwnd, &mut wr);
            let w = (wr.right - wr.left).max(1);
            let h = (wr.bottom - wr.top).max(1);
            // Capture from desktop compositor DC since WS_EX_NOREDIRECTIONBITMAP has no GDI surface.
            let dc = GetDC(std::ptr::null_mut());
            if dc.is_null() { return false; }
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, w, h);
            let old = SelectObject(mem, bmp as *mut _);
            let ok = BitBlt(mem, 0, 0, w, h, dc, wr.left, wr.top, SRCCOPY) != 0;

            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(mem, bmp, 0, h as u32, pixels.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);

            SelectObject(mem, old);
            DeleteObject(bmp as *mut _);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), dc);
            if !ok || lines == 0 {
                return false;
            }
            for px in pixels.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            if let Ok(png) = crate::modules::circle_search::capture::encode_png(w as u32, h as u32, &pixels) {
                return std::fs::write(path, png).is_ok();
            }
            false
        }
    }

    fn run_verify_shots(&mut self, dir: &std::path::Path) {
        let _ = std::fs::create_dir_all(dir);
        let shots = [
            (Tab::Home, "dark", "00_home.png"),
            (Tab::Voice, "dark", "01_voice.png"),
            (Tab::Commands, "dark", "02_commands.png"),
            (Tab::Search, "dark", "03_circle_search.png"),
            (Tab::Companion, "dark", "04_phone_link.png"),
            (Tab::Scrcpy, "dark", "05_screen_mirror.png"),
            (Tab::System, "dark", "06_system.png"),
            (Tab::About, "dark", "07_about.png"),
            (Tab::System, "light", "08_system_light.png"),
            (Tab::Home, "light", "09_home_light.png"),
        ];
        let orig_mode = self.st.settings.theme_mode.clone();
        for (tab, mode, fname) in shots {
            self.st.tab = tab;
            self.st.scroll_y = 0.0;
            self.st.settings.theme_mode = mode.to_string();
            self.st.refresh_theme();
            self.d2d.set_scale(self.scale);
            render::draw(&mut self.d2d, &mut self.st, self.win_w, self.win_h);
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                    &mut msg,
                    std::ptr::null_mut(),
                    0,
                    0,
                    windows_sys::Win32::UI::WindowsAndMessaging::PM_REMOVE,
                ) != 0
                {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(80));
            render::draw(&mut self.d2d, &mut self.st, self.win_w, self.win_h);
            let _ = self.capture_bmp(&dir.join(fname));
        }
        self.st.settings.theme_mode = orig_mode;
        self.st.refresh_theme();
        crate::modules::circle_search::smart_popup::render_verify_shots(dir);
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn preferred_mirror_serial(devices: &[nexus_mirror_engine::DeviceInfo]) -> Option<String> {
    devices
        .iter()
        .filter(|d| d.state == "device")
        .min_by_key(|d| (d.is_wireless, !d.serial.ends_with(":5555")))
        .map(|d| d.serial.clone())
}

fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let hdata = GetClipboardData(13 /* CF_UNICODETEXT */);
        let out = if !hdata.is_null() {
            let ptr = GlobalLock(hdata) as *const u16;
            let text = if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 1024 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                Some(String::from_utf16_lossy(slice))
            } else {
                None
            };
            GlobalUnlock(hdata);
            text
        } else {
            None
        };
        CloseClipboard();
        out
    }
}

fn write_clipboard_text(hwnd: HWND, text: &str) {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    let wide = to_wide(text);
    let bytes = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if !hmem.is_null() {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(hmem);
                SetClipboardData(13 /* CF_UNICODETEXT */, hmem);
            }
        }
        CloseClipboard();
    }
}

fn load_app_icon(size: i32) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let Ok(exe) = std::env::current_exe() else {
        return std::ptr::null_mut();
    };
    let wpath = to_wide(&exe.to_string_lossy());
    let mut big = std::ptr::null_mut();
    let mut small = std::ptr::null_mut();
    let count = unsafe {
        windows_sys::Win32::UI::Shell::ExtractIconExW(wpath.as_ptr(), 0, &mut big, &mut small, 1)
    };
    if count == 0 {
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        return unsafe {
            LoadImageW(
                hinst,
                std::ptr::dangling::<u16>(),
                IMAGE_ICON,
                size,
                size,
                LR_SHARED | LR_DEFAULTSIZE,
            )
        };
    }
    if size <= 16 {
        if !big.is_null() {
            unsafe { let _ = DestroyIcon(big); }
        }
        small
    } else {
        if !small.is_null() {
            unsafe { let _ = DestroyIcon(small); }
        }
        big
    }
}

pub fn run_native_ui(
    shared_settings: Arc<Mutex<AuraSettings>>,
    start_silent: bool,
    verify_dir: Option<PathBuf>,
) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls = to_wide("NexusMainWindowD2D");
        let title = to_wide("Nexus");
        let icon_big = load_app_icon(32);
        let icon_sm = load_app_icon(16);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon_big,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: icon_sm,
        };
        let _ = RegisterClassExW(&wc);

        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let ww = DEFAULT_W as i32;
        let wh = DEFAULT_H as i32;
        let wx = ((sw - ww) / 2).max(20);
        let wy = ((sh - wh) / 2).max(20);

        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            wx,
            wy,
            ww,
            wh,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let phys_w = (DEFAULT_W * scale).round() as i32;
        let phys_h = (DEFAULT_H * scale).round() as i32;
        let px = ((sw - phys_w) / 2).max(0);
        let py = ((sh - phys_h) / 2).max(0);
        SetWindowPos(hwnd, std::ptr::null_mut(), px, py, phys_w, phys_h, SWP_NOZORDER | SWP_FRAMECHANGED);

        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(hwnd, &mut rc);
        let cw = (rc.right - rc.left).max(1) as u32;
        let ch = (rc.bottom - rc.top).max(1) as u32;

        let d2d = match D2d::new(hwnd as isize, cw, ch) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("Direct2D init failed: {e}");
                DestroyWindow(hwnd);
                return;
            }
        };

        let initial = shared_settings.lock().unwrap().clone();
        let mut ctx = Box::new(WindowCtx {
            hwnd: hwnd as isize,
            d2d,
            st: UiState::new(initial),
            shared_settings,
            scale,
            win_w: cw as f32 / scale,
            win_h: ch as f32 / scale,
            tray_added: false,
            verify_dir: verify_dir.clone(),
        });
        ctx.apply_dwm_caption();
        events::register_ui_hwnd(hwnd as isize);

        if verify_dir.is_none() {
            ctx.add_tray_icon();
        }

        let ptr = Box::into_raw(ctx);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);

        if let Some(dir) = verify_dir {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            std::thread::sleep(Duration::from_millis(120));
            (*ptr).run_verify_shots(&dir);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = Box::from_raw(ptr);
            DestroyWindow(hwnd);
            return;
        }

        if start_silent {
            hide_to_tray(hwnd as isize);
        } else {
            (*ptr).handle_show_from_tray();
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        events::register_ui_hwnd(0);
        if !icon_big.is_null() {
            let _ = DestroyIcon(icon_big);
        }
        if !icon_sm.is_null() {
            let _ = DestroyIcon(icon_sm);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let mut dropped = Box::from_raw(ptr);
        dropped.remove_tray_icon();
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Handle WM_NCCALCSIZE before GWLP_USERDATA is set so Windows never draws a default frame/white edge.
    if msg == WM_NCCALCSIZE {
        if wparam != 0 {
            if IsZoomed(hwnd) != 0 {
                let params = &mut *(lparam as *mut NCCALCSIZE_PARAMS);
                let fx = GetSystemMetrics(SM_CXFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                let fy = GetSystemMetrics(SM_CYFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                params.rgrc[0].left += fx;
                params.rgrc[0].right -= fx;
                params.rgrc[0].top += fy;
                params.rgrc[0].bottom -= fy;
            }
            return 0;
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCACTIVATE {
        return 1;
    }
    if msg == WM_ERASEBKGND {
        return 1;
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowCtx;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *ptr;

    match msg {
        WM_GETMINMAXINFO => {
            let mmi = lparam as *mut windows_sys::Win32::UI::WindowsAndMessaging::MINMAXINFO;
            if !mmi.is_null() {
                let fw = (MIN_W * ctx.scale).round() as i32;
                let fh = (MIN_H * ctx.scale).round() as i32;
                (*mmi).ptMinTrackSize.x = fw;
                (*mmi).ptMinTrackSize.y = fh;
                (*mmi).ptMaxTrackSize.x = fw;
                (*mmi).ptMaxTrackSize.y = fh;
            }
            0
        }
        WM_NCHITTEST => {
            let sx = (lparam & 0xFFFF) as i16 as i32;
            let sy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(hwnd, &mut wr);
            let lx = (sx - wr.left) as f32 / ctx.scale;
            let ly = (sy - wr.top) as f32 / ctx.scale;
            if ctx.st.drag_regions.iter().any(|r| r.contains(lx, ly)) {
                return HTCAPTION as isize;
            }
            HTCLIENT as isize
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            if new_dpi > 0 {
                ctx.scale = new_dpi as f32 / 96.0;
            }
            let suggested = lparam as *const RECT;
            if !suggested.is_null() {
                let r = &*suggested;
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER,
                );
            }
            ctx.invalidate();
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) != 0 && IsIconic(hwnd) == 0 && IsWindowVisible(hwnd) != 0 {
                ctx.sync_anim_timer();
                ctx.d2d.set_scale(ctx.scale);
                render::draw(&mut ctx.d2d, &mut ctx.st, ctx.win_w, ctx.win_h);
            }
            0
        }
        WM_SIZE => {
            let cw = (lparam & 0xFFFF) as u32;
            let ch = ((lparam >> 16) & 0xFFFF) as u32;
            if cw > 0 && ch > 0 && IsIconic(hwnd) == 0 {
                ctx.d2d.resize(cw, ch);
                ctx.win_w = cw as f32 / ctx.scale;
                ctx.win_h = ch as f32 / ctx.scale;
                ctx.d2d.set_scale(ctx.scale);
                render::draw(&mut ctx.d2d, &mut ctx.st, ctx.win_w, ctx.win_h);
            }
            ctx.sync_anim_timer();
            0
        }
        WM_PAINT => {
            ctx.d2d.set_scale(ctx.scale);
            render::draw(&mut ctx.d2d, &mut ctx.st, ctx.win_w, ctx.win_h);
            ValidateRect(hwnd, std::ptr::null());
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u32 == HTCLIENT {
                let over_hit = ctx.st.hits.iter().any(|(r, _)| r.contains(ctx.st.mx, ctx.st.my));
                let cur = if matches!(
                    ctx.st.focus,
                    TextFocus::CmdSearch | TextFocus::MirrorIp | TextFocus::MirrorPort | TextFocus::LinkLabel | TextFocus::LinkUrl
                )
                    && over_hit
                    && ctx
                        .st
                        .hits
                        .iter()
                        .any(|(r, a)| r.contains(ctx.st.mx, ctx.st.my) && matches!(a, HitAction::FocusInput(_)))
                {
                    IDC_IBEAM
                } else if over_hit {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(LoadCursorW(
                    std::ptr::null_mut(),
                    cur,
                ));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let lx = (lparam & 0xFFFF) as i16 as f32 / ctx.scale;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / ctx.scale;
            ctx.st.mx = lx;
            ctx.st.my = ly;
            if ctx.st.dragging_sens {
                ctx.update_sens_from_x(lx, ctx.st.sens_slider_rect);
            }
            ctx.invalidate();
            0
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam & 0xFFFF) as i16 as f32 / ctx.scale;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / ctx.scale;
            ctx.st.mx = lx;
            ctx.st.my = ly;
            if ctx.st.drag_regions.iter().any(|r| r.contains(lx, ly)) {
                SendMessageW(hwnd, 0x00A1 /* WM_NCLBUTTONDOWN */, HTCAPTION as usize, 0);
                return 0;
            }
            if let Some((_, act)) = ctx
                .st
                .hits
                .iter()
                .rev()
                .find(|(r, _)| r.contains(lx, ly))
                .cloned()
            {
                if !matches!(act, HitAction::FocusInput(_)) {
                    ctx.st.focus = TextFocus::None;
                }
                ctx.handle_hit(act);
            } else {
                ctx.st.focus = TextFocus::None;
                ctx.invalidate();
            }
            0
        }
        WM_LBUTTONUP => {
            if ctx.st.dragging_sens {
                ctx.st.dragging_sens = false;
                let _ = ReleaseCapture();
                ctx.persist_settings();
            }
            0
        }
        WM_RBUTTONUP => {
            let lx = (lparam & 0xFFFF) as i16 as f32 / ctx.scale;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / ctx.scale;
            if let Some((_, focus_kind)) = ctx
                .st
                .input_rects
                .iter()
                .rev()
                .find(|(r, _)| r.contains(lx, ly))
                .cloned()
            {
                ctx.st.focus = focus_kind;
                ctx.invalidate();
                ctx.show_input_context_menu();
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            ctx.st.scroll_y = (ctx.st.scroll_y - delta * 42.0).clamp(0.0, ctx.st.max_scroll);
            ctx.invalidate();
            0
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32) {
                ctx.handle_char(ch);
            }
            0
        }
        WM_KEYDOWN => {
            ctx.handle_keydown(wparam as u16);
            0
        }
        WM_SETTINGCHANGE => {
            if ctx.st.settings.theme_mode == "system" {
                ctx.st.refresh_theme();
                ctx.apply_dwm_caption();
                ctx.invalidate();
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                let mut redraw = false;
                if ctx.st.home_pulse > 0.0 {
                    ctx.st.home_pulse = (ctx.st.home_pulse - 0.14).max(0.0);
                    redraw = true;
                }
                if ctx.st.tab == Tab::Voice
                    && ctx.st.settings.module_enabled("voice")
                    && !ctx.st.mic_muted
                {
                    let lvl = events::get_mic_level();
                    ctx.st.mic_level_smooth = ctx.st.mic_level_smooth * 0.65 + lvl * 0.35;
                    for i in 0..12 {
                        let env = ((i as f32 + 0.5) / 12.0 * std::f32::consts::PI).sin();
                        let target = ctx.st.mic_level_smooth * env;
                        ctx.st.meter_bars[i] = ctx.st.meter_bars[i] * 0.6 + target * 0.4;
                    }
                    redraw = true;
                }
                if redraw {
                    ctx.invalidate();
                } else {
                    ctx.sync_anim_timer();
                }
            } else if wparam == TIMER_TOAST {
                let _ = KillTimer(hwnd, TIMER_TOAST);
                ctx.st.toast = None;
                ctx.st.home_boost_note.clear();
                ctx.invalidate();
            } else if wparam == TIMER_VOICE_RESET {
                let _ = KillTimer(hwnd, TIMER_VOICE_RESET);
                if ctx.st.voice_status == "Completed" || ctx.st.voice_status == "Unknown" {
                    ctx.st.voice_status = "Listening".to_string();
                }
                ctx.invalidate();
            } else if wparam == TIMER_QR_POLL {
                let (state, message) = scrcpy::sc_qr_status();
                ctx.st.mirror_qr_state = state.clone();
                ctx.st.mirror_qr_msg = message;
                if state == "done" || state == "error" || state == "idle" {
                    let _ = KillTimer(hwnd, TIMER_QR_POLL);
                    if state == "done" {
                        ctx.st.mirror_qr = None;
                        ctx.refresh_devices();
                        ctx.show_toast("Phone paired wirelessly");
                    }
                }
                ctx.invalidate();
            } else if wparam == TIMER_HOME_STATS {
                if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && ctx.st.tab == Tab::Home {
                    ctx.refresh_home_stats(false);
                } else {
                    let _ = KillTimer(hwnd, TIMER_HOME_STATS);
                }
            } else if wparam == TIMER_BOOST_SPIN {
                let done = ctx
                    .st
                    .home_boost_start
                    .map(|t0| t0.elapsed().as_secs_f32() >= 1.25)
                    .unwrap_or(true);
                if ctx.st.home_boosting && !done {
                    ctx.st.home_boost_spin += 0.22;
                    ctx.invalidate();
                } else {
                    ctx.st.home_boosting = false;
                    ctx.st.home_boost_start = None;
                    ctx.st.home_boost_spin = 0.0;
                    let _ = KillTimer(hwnd, TIMER_BOOST_SPIN);
                    if !ctx.st.home_boost_note.is_empty() {
                        // Show boost summary cleanly inside the bottom footer line (no overlapping toast).
                        let _ = SetTimer(hwnd, TIMER_TOAST, 4200, None);
                    }
                    ctx.invalidate();
                }
            }
            0
        }
        WM_APP_UI_EVENT => {
            ctx.drain_events();
            0
        }
        WM_APP_ASYNC_DONE => {
            ctx.drain_async();
            0
        }
        WM_APP_SHOW_SETTINGS => {
            ctx.handle_show_from_tray();
            0
        }
        WM_APP_TRAY => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                ctx.handle_show_from_tray();
            } else if ev == WM_RBUTTONUP {
                ctx.show_tray_menu();
            }
            0
        }
        WM_CLOSE => {
            if ctx.verify_dir.is_some() {
                DestroyWindow(hwnd);
            } else {
                hide_to_tray(hwnd as isize);
            }
            0
        }
        WM_DESTROY => {
            ctx.remove_tray_icon();
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::preferred_mirror_serial;
    use nexus_mirror_engine::DeviceInfo;

    fn dev(serial: &str, state: &str, is_wireless: bool) -> DeviceInfo {
        DeviceInfo {
            serial: serial.to_string(),
            state: state.to_string(),
            model: "Phone".to_string(),
            is_wireless,
        }
    }

    #[test]
    fn preferred_mirror_serial_prioritizes_ready_usb_then_5555() {
        assert_eq!(preferred_mirror_serial(&[]), None);
        assert_eq!(
            preferred_mirror_serial(&[dev("RE608EL1", "unauthorized", false)]),
            None
        );
        assert_eq!(
            preferred_mirror_serial(&[
                dev("192.168.1.10:37123", "device", true),
                dev("192.168.1.10:5555", "device", true),
            ]),
            Some("192.168.1.10:5555".to_string())
        );
        assert_eq!(
            preferred_mirror_serial(&[
                dev("192.168.1.10:5555", "device", true),
                dev("RE608EL1", "device", false),
            ]),
            Some("RE608EL1".to_string())
        );
    }
}
