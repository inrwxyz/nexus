//! Hit-action handlers and native popup menus for the main Nexus window.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, IsZoomed, KillTimer,
    SetForegroundWindow, SetTimer, ShowWindow, TrackPopupMenu, MF_CHECKED, MF_STRING, MF_UNCHECKED,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
};

use super::{
    hide_to_tray, post_async, preferred_mirror_serial, to_wide, AsyncMsg, WindowCtx,
    TIMER_BOOST_SPIN, TIMER_QR_POLL,
};
use crate::companion;
use crate::events;
use crate::island_bridge;
use crate::modules::{circle_search, scrcpy};
use crate::settings::AuraSettings;
use crate::ui::commands_data::TARGET_LANGS;
use crate::ui::state::{HitAction, Rect, Tab, TextFocus};
use crate::updater;
use crate::MIC_MUTED;

impl WindowCtx {
    pub(super) fn handle_hit(&mut self, action: HitAction) {
        match action {
            HitAction::Nav(tab) => {
                if self.st.tab != tab {
                    self.st.tab = tab;
                    self.st.scroll_y = 0.0;
                    self.st.focus = TextFocus::None;
                    self.stop_hotkey_record();
                    self.st.home_show_shortcut_modal = false;
                    self.st.home_show_link_modal = false;
                    self.st.home_show_app_modal = false;
                }
                if tab == Tab::Home {
                    self.refresh_home_stats(true);
                    self.ensure_favicons_requested();
                } else if tab == Tab::Voice {
                    self.st.home_pulse = 1.0;
                } else if tab == Tab::Scrcpy {
                    self.st.mirror_running = scrcpy::sc_active();
                    self.st.mirror_starting = scrcpy::sc_starting();
                    self.refresh_devices();
                }
                self.sync_anim_timer();
            }
            HitAction::WinMinimize => unsafe {
                ShowWindow(self.hwnd as _, SW_MINIMIZE);
            },
            HitAction::WinMaximize => unsafe {
                if IsZoomed(self.hwnd as _) != 0 {
                    ShowWindow(self.hwnd as _, SW_RESTORE);
                    self.st.is_maximized = false;
                } else {
                    ShowWindow(self.hwnd as _, SW_MAXIMIZE);
                    self.st.is_maximized = true;
                }
            },
            HitAction::WinClose => {
                self.stop_hotkey_record();
                hide_to_tray(self.hwnd);
            }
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
                self.st.settings.home.toolbar_auto_hide = !self.st.settings.home.toolbar_auto_hide;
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
                self.st.home_show_app_modal = false;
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
            HitAction::HomeToggleApps => {
                self.st.settings.home.apps_enabled = !self.st.settings.home.apps_enabled;
                self.persist_settings();
            }
            HitAction::HomeStepAppsRail(delta) => {
                let cur = self.st.settings.home.apps_rail_visible as i16;
                let next = (cur + delta as i16).clamp(4, 12) as u8;
                if next != self.st.settings.home.apps_rail_visible {
                    self.st.settings.home.apps_rail_visible = next;
                    self.persist_settings();
                }
            }
            HitAction::HomeOpenAddApp => {
                if self.st.settings.home.pinned_apps.len() < crate::modules::app_icons::MAX_PINNED_APPS {
                    if self.st.scanned_apps.is_empty() && !self.st.apps_scanning {
                        self.st.apps_scanning = true;
                        let hwnd = self.hwnd;
                        std::thread::spawn(move || {
                            let com_ok = unsafe {
                                windows::Win32::System::Com::CoInitializeEx(
                                    None,
                                    windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                                )
                                .is_ok()
                            };
                            let mut list = crate::app_launcher::scan_apps();
                            let mut seen_names: std::collections::HashSet<String> = list
                                .iter()
                                .map(|a| a.name.to_ascii_lowercase())
                                .collect();
                            for (name, target) in crate::modules::smart_search::list_store_apps() {
                                if seen_names.insert(name.to_ascii_lowercase()) {
                                    list.push(crate::app_launcher::App {
                                        name,
                                        id: target,
                                    });
                                }
                            }
                            list.sort_by_key(|a| a.name.to_ascii_lowercase());
                            if com_ok {
                                unsafe { windows::Win32::System::Com::CoUninitialize() };
                            }
                            post_async(hwnd, AsyncMsg::ScannedAppsReady(list));
                        });
                    }
                    self.st.app_search_in.clear();
                    self.st.app_path_in.clear();
                    self.st.app_label_in.clear();
                    self.st.apps_modal_scroll = 0;
                    self.st.home_app_modal_tab = 0;
                    self.st.home_show_app_modal = true;
                    self.st.home_show_shortcut_modal = false;
                    self.st.home_show_link_modal = false;
                    self.st.focus = TextFocus::AppSearch;
                } else {
                    self.show_toast("Pinned apps limit reached");
                }
            }
            HitAction::HomeSwitchAppModalTab(idx) => {
                self.st.home_app_modal_tab = idx;
                self.st.focus = if idx == 0 { TextFocus::AppSearch } else { TextFocus::AppPath };
            }
            HitAction::HomeAddScannedApp(orig_idx) => {
                if let Some(app) = self.st.scanned_apps.get(orig_idx).cloned() {
                    if let Some((clean_path, auto_lbl, is_folder)) = crate::modules::app_icons::validate_pinned_path(&app.id) {
                        if self.st.settings.home.pinned_apps.len() < crate::modules::app_icons::MAX_PINNED_APPS
                            && !self.st.settings.home.pinned_apps.iter().any(|x| x.path.eq_ignore_ascii_case(&clean_path))
                        {
                            let label = if app.name.trim().is_empty() {
                                auto_lbl
                            } else {
                                app.name.trim().chars().take(24).collect()
                            };
                            self.st.settings.home.pinned_apps.push(crate::settings::PinnedApp {
                                label: label.clone(),
                                path: clean_path,
                                is_folder,
                            });
                            self.st.settings.home.apps_enabled = true;
                            self.persist_settings();
                            self.show_toast(format!("Pinned {label}"));
                        }
                    } else {
                        self.show_toast("Shortcut path not found on PC");
                    }
                }
            }
            HitAction::HomeSaveAppPath => {
                if let Some((clean_path, auto_lbl, is_folder)) = crate::modules::app_icons::validate_pinned_path(&self.st.app_path_in) {
                    if self.st.settings.home.pinned_apps.len() >= crate::modules::app_icons::MAX_PINNED_APPS {
                        self.show_toast("Pinned apps limit reached");
                        return;
                    }
                    if self.st.settings.home.pinned_apps.iter().any(|x| x.path.eq_ignore_ascii_case(&clean_path)) {
                        self.show_toast("Already pinned");
                        return;
                    }
                    let label = if self.st.app_label_in.trim().is_empty() {
                        auto_lbl
                    } else {
                        self.st.app_label_in.trim().chars().take(24).collect()
                    };
                    self.st.settings.home.pinned_apps.push(crate::settings::PinnedApp {
                        label: label.clone(),
                        path: clean_path,
                        is_folder,
                    });
                    self.st.settings.home.apps_enabled = true;
                    self.st.home_show_app_modal = false;
                    self.st.focus = TextFocus::None;
                    self.persist_settings();
                    self.show_toast(format!("Pinned {label}"));
                } else {
                    self.show_toast("Enter an existing .exe, .lnk, or folder path");
                }
            }
            HitAction::HomeLaunchPinnedApp(idx) => {
                if let Some(item) = self.st.settings.home.pinned_apps.get(idx).cloned() {
                    std::thread::spawn(move || {
                        crate::modules::app_icons::launch_pinned_item(&item.path, item.is_folder);
                    });
                }
            }
            HitAction::HomeRemovePinnedApp(idx) => {
                if idx < self.st.settings.home.pinned_apps.len() {
                    self.st.settings.home.pinned_apps.remove(idx);
                    self.persist_settings();
                }
            }
            HitAction::HomeToggleQuickLinks => {
                self.st.settings.home.quick_links_enabled = !self.st.settings.home.quick_links_enabled;
                self.persist_settings();
                self.ensure_favicons_requested();
            }
            HitAction::HomeCycleBrowser => self.show_browser_dropdown(false),
            HitAction::SearchCycleBrowser => self.show_browser_dropdown(true),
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
                        self.st.settings.home.quick_links.push(crate::settings::QuickLink { label: lbl, url });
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
                self.st.home_show_app_modal = false;
                self.st.focus = TextFocus::None;
            }
            HitAction::FocusInput(f) => {
                self.st.focus = f;
                self.stop_hotkey_record();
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
                self.st.voice_log = format!("Cleared · say \"{}\" to begin…", self.st.default_wake_phrase());
            }
            HitAction::ToggleModule(key) => {
                let cur = self.st.settings.module_enabled(key);
                self.st.settings.modules.entry(key.to_string()).or_default().enabled = !cur;
                self.persist_settings();
                if key == "scrcpy" && !cur {
                    self.refresh_devices();
                }
            }
            HitAction::SetWakeWord(w) => {
                self.st.settings.wake_word = w.to_string();
                if self.st.voice_log.starts_with("Say \"") || self.st.voice_log.starts_with("Cleared · say \"") {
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
            HitAction::StartHotkeyRecord => {
                self.st.focus = TextFocus::None;
                if self.st.recording_hotkey {
                    self.stop_hotkey_record();
                } else {
                    self.st.recording_hotkey = true;
                    let _ = crate::modules::circle_search::set_hotkey_paused(true);
                }
            }
            HitAction::SetCsAction(a) => {
                self.st.settings.circle_search.default_action = a.to_string();
                self.persist_settings();
            }
            HitAction::CycleCsLang => {
                let idx = TARGET_LANGS.iter().position(|(c, _)| *c == self.st.settings.circle_search.target_lang).unwrap_or(0);
                self.st.settings.circle_search.target_lang = TARGET_LANGS[(idx + 1) % TARGET_LANGS.len()].0.to_string();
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
                self.st.settings.companion.keyboard_relay = !self.st.settings.companion.keyboard_relay;
                self.persist_settings();
            }
            HitAction::SensitivitySlider(track) => {
                self.st.dragging_sens = true;
                self.update_sens_from_x(self.st.mx, track);
                unsafe { SetCapture(self.hwnd as _); }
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
            HitAction::TermModalAck => self.st.term_modal_ack = !self.st.term_modal_ack,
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
                    let res = scrcpy::sc_remove_device(serial).await.map(|_| "Device removed".to_string());
                    post_async(hwnd, AsyncMsg::MirrorAction(res));
                });
            }
            HitAction::MirrorQrToggle => {
                if self.st.mirror_qr.is_some() {
                    scrcpy::sc_qr_cancel();
                    self.st.mirror_qr = None;
                    self.st.mirror_qr_state = "idle".to_string();
                    self.st.mirror_qr_msg.clear();
                    unsafe { let _ = KillTimer(self.hwnd as _, TIMER_QR_POLL); }
                } else {
                    if !self.st.settings.module_enabled("scrcpy") {
                        self.show_toast("Enable Screen Mirror first");
                        return;
                    }
                    match scrcpy::sc_qr_start_matrix() {
                        Ok(m) => {
                            self.st.mirror_qr = Some(m);
                            self.st.mirror_show_pair_code = false;
                            self.st.mirror_show_ip_connect = false;
                            self.st.mirror_qr_state = "waiting".to_string();
                            self.st.mirror_qr_msg = "Scan the QR code on your phone".to_string();
                            unsafe { let _ = SetTimer(self.hwnd as _, TIMER_QR_POLL, 600, None); }
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
            }
            HitAction::MirrorTogglePairCode => {
                self.st.mirror_show_pair_code = !self.st.mirror_show_pair_code;
                if self.st.mirror_show_pair_code {
                    self.st.mirror_show_ip_connect = false;
                    self.st.focus = if self.st.mirror_pair_ip.trim().is_empty() {
                        TextFocus::PairIp
                    } else if self.st.mirror_pair_port.trim().is_empty() {
                        TextFocus::PairPort
                    } else {
                        TextFocus::PairCode
                    };
                    self.refresh_devices();
                } else if matches!(self.st.focus, TextFocus::PairIp | TextFocus::PairPort | TextFocus::PairCode) {
                    self.st.focus = TextFocus::None;
                }
            }
            HitAction::MirrorToggleIpConnect => {
                self.st.mirror_show_ip_connect = !self.st.mirror_show_ip_connect;
                if self.st.mirror_show_ip_connect {
                    self.st.mirror_show_pair_code = false;
                    self.st.focus = if self.st.mirror_ip.trim().is_empty() {
                        TextFocus::MirrorIp
                    } else {
                        TextFocus::MirrorPort
                    };
                    self.refresh_devices();
                } else if matches!(self.st.focus, TextFocus::MirrorIp | TextFocus::MirrorPort) {
                    self.st.focus = TextFocus::None;
                }
            }
            HitAction::MirrorPairCode => {
                if !self.st.settings.module_enabled("scrcpy") {
                    self.show_toast("Enable Screen Mirror first");
                    return;
                }
                if self.st.mirror_pairing {
                    return;
                }
                let ip = self.st.mirror_pair_ip.trim().to_string();
                let Ok(port) = self.st.mirror_pair_port.trim().parse::<u16>() else {
                    self.show_toast("Enter the pairing port from 'Pair with pairing code'");
                    return;
                };
                let code = self.st.mirror_pair_code.trim().to_string();
                let hwnd = self.hwnd;
                self.st.mirror_pairing = true;
                self.st.mirror_status = format!("Pairing with {ip}:{port}…");
                crate::runtime::spawn(async move {
                    let res = scrcpy::sc_pair_code(ip, port, code).await;
                    post_async(hwnd, AsyncMsg::MirrorAction(res));
                });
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
                    let res = scrcpy::sc_make_permanent(serial).await.map(|c| format!("Saved {}:{}", c.ip, c.port));
                    post_async(hwnd, AsyncMsg::MirrorAction(res));
                });
            }
            HitAction::MirrorStartStop => {
                if scrcpy::sc_active() || scrcpy::sc_starting() || self.st.mirror_starting {
                    scrcpy::sc_stop();
                    self.st.mirror_running = false;
                    self.st.mirror_starting = false;
                    self.st.mirror_status = "Not running".to_string();
                } else if !self.st.settings.module_enabled("scrcpy") {
                    self.show_toast("Enable Screen Mirror first");
                    return;
                } else {
                    let serial = preferred_mirror_serial(&self.st.mirror_devices);
                    let opts = self.st.mirror_prefs.to_opts(serial);
                    let hwnd = self.hwnd;
                    self.st.mirror_starting = true;
                    self.st.mirror_status = "Starting mirror…".to_string();
                    crate::runtime::spawn(async move {
                        let res = scrcpy::sc_start(opts).await;
                        post_async(hwnd, AsyncMsg::MirrorAction(res));
                    });
                }
            }
            HitAction::MirrorSetRes(v) => { self.st.mirror_prefs.max_size = v; self.save_and_live_update_mirror(); }
            HitAction::MirrorSetBitrate(v) => { self.st.mirror_prefs.bitrate_mbps = v; self.save_and_live_update_mirror(); }
            HitAction::MirrorSetFps(v) => { self.st.mirror_prefs.max_fps = v; self.save_and_live_update_mirror(); }
            HitAction::MirrorToggleScreenOff => { self.st.mirror_prefs.turn_screen_off = !self.st.mirror_prefs.turn_screen_off; self.save_and_live_update_mirror(); }
            HitAction::MirrorToggleAudio => { self.st.mirror_prefs.audio_enabled = !self.st.mirror_prefs.audio_enabled; self.save_and_live_update_mirror(); }
            HitAction::MirrorSetAudioBuf(v) => { self.st.mirror_prefs.audio_buffer_ms = v; self.save_and_live_update_mirror(); }
            HitAction::MirrorSetAudioCodec(c) => { self.st.mirror_prefs.audio_codec = c.to_string(); self.save_and_live_update_mirror(); }
            HitAction::MirrorToggleAudioDup => { self.st.mirror_prefs.audio_dup = !self.st.mirror_prefs.audio_dup; self.save_and_live_update_mirror(); }
            HitAction::ToggleStartup => { self.st.settings.launch_at_login = !self.st.settings.launch_at_login; self.persist_settings(); }
            HitAction::ToggleAutoUpdater => { self.st.settings.auto_updater = !self.st.settings.auto_updater; self.persist_settings(); }
            HitAction::SetThemeMode(mode) => { self.st.settings.theme_mode = mode.to_string(); self.persist_settings(); }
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
                let armed_fresh = self.st.reset_armed_at.map(|t| t.elapsed() < Duration::from_secs(4)).unwrap_or(false);
                if self.st.reset_armed && armed_fresh {
                    self.st.reset_armed = false;
                    self.st.reset_armed_at = None;
                    let def = AuraSettings { theme_mode: self.st.settings.theme_mode.clone(), ..Default::default() };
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
                        self.st.update_status = format!("Downloading Inex Link v{} installer…", info.latest_version);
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

    pub(super) fn update_sens_from_x(&mut self, mx: f32, track: Rect) {
        if track.w <= 1.0 {
            return;
        }
        let f = ((mx - track.x) / track.w).clamp(0.0, 1.0);
        self.st.settings.companion.sensitivity = ((0.5 + f * 2.0) * 10.0).round() / 10.0;
        self.invalidate();
    }

    /// Shows independent browser picker for Search (`for_search = true`) or Quick Links (`false`).
    fn show_browser_dropdown(&mut self, for_search: bool) {
        let installed = crate::modules::smart_search::detect_installed_browsers();
        let mut opts: Vec<(String, String)> = vec![(String::new(), "Default".to_string())];
        for b in installed {
            opts.push((b.id.to_string(), b.label.to_string()));
        }
        let cur = if for_search {
            self.st.settings.home.search_browser.clone()
        } else {
            self.st.settings.home.browser.clone()
        };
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
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, self.hwnd as _, std::ptr::null());
            DestroyMenu(menu);
            if cmd >= 4000 {
                if let Some((picked, _)) = opts.get((cmd - 4000) as usize) {
                    if for_search {
                        self.st.settings.home.search_browser = picked.clone();
                    } else {
                        self.st.settings.home.browser = picked.clone();
                    }
                    self.persist_settings();
                }
            }
        }
    }

    pub(super) fn show_input_context_menu(&mut self) {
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
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, self.hwnd as _, std::ptr::null());
            DestroyMenu(menu);
            match cmd as usize {
                CMD_PASTE => self.paste_into_focused(),
                CMD_COPY => self.copy_focused(),
                CMD_CLEAR => self.clear_focused(),
                _ => {}
            }
        }
    }
}
