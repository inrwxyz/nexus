//! Event drains, async completion pump, and screenshot verification harness.

use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, GetWindowRect, KillTimer, PeekMessageW, PostQuitMessage,
    SetTimer, TranslateMessage, MSG, PM_REMOVE,
};

use super::{async_queue, AsyncMsg, WindowCtx, TIMER_VOICE_RESET};
use crate::events::{self, UiEvent};
use crate::modules::{circle_search, scrcpy};
use crate::ui::render;
use crate::ui::state::Tab;

impl WindowCtx {
    pub(super) fn drain_events(&mut self) {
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
                    self.st.mirror_running = scrcpy::sc_active();
                    self.st.mirror_starting = scrcpy::sc_starting();
                    if !self.st.mirror_running && !self.st.mirror_starting {
                        self.st.mirror_status = "Not running".to_string();
                    }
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
                UiEvent::OpenAddApp => {
                    self.handle_show_from_tray();
                    self.st.tab = Tab::Home;
                    self.st.scroll_y = 0.0;
                    self.handle_hit(crate::ui::state::HitAction::HomeOpenAddApp);
                }
            }
        }
        self.invalidate();
    }

    pub(super) fn drain_async(&mut self) {
        let msgs: Vec<AsyncMsg> = async_queue().lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect();
        for m in msgs {
            match m {
                AsyncMsg::Devices(res) => {
                    self.st.mirror_checking = false;
                    match res {
                        Ok(devs) => {
                            for d in &devs {
                                if d.is_wireless && d.state == "device" {
                                    if let Some((ip, port)) = scrcpy::parse_ipv4_endpoint(&d.serial) {
                                        if self.st.focus != crate::ui::state::TextFocus::MirrorIp {
                                            self.st.mirror_ip = ip.clone();
                                        }
                                        if self.st.focus != crate::ui::state::TextFocus::PairIp {
                                            self.st.mirror_pair_ip = ip;
                                        }
                                        if self.st.focus != crate::ui::state::TextFocus::MirrorPort {
                                            self.st.mirror_port = port.to_string();
                                        }
                                        break;
                                    }
                                }
                            }
                            self.st.mirror_devices = devs;
                            if self.st.mirror_devices.is_empty() && !self.st.mirror_running {
                                self.st.mirror_status = "No USB or Wi-Fi ADB device connected".to_string();
                            }
                        }
                        Err(e) => self.st.mirror_status = e,
                    }
                }
                AsyncMsg::MirrorHints(hints) => {
                    if let Some(ip) = hints.ip {
                        if self.st.focus != crate::ui::state::TextFocus::MirrorIp {
                            self.st.mirror_ip = ip.clone();
                        }
                        if self.st.focus != crate::ui::state::TextFocus::PairIp {
                            self.st.mirror_pair_ip = ip;
                        }
                    }
                    if let Some(cp) = hints.connect_port {
                        if self.st.focus != crate::ui::state::TextFocus::MirrorPort {
                            self.st.mirror_port = cp.to_string();
                        }
                    }
                    if let Some(pp) = hints.pair_port {
                        if self.st.focus != crate::ui::state::TextFocus::PairPort
                            && self.st.mirror_pair_port.trim().is_empty()
                        {
                            self.st.mirror_pair_port = pp.to_string();
                        }
                    }
                }
                AsyncMsg::MirrorAction(res) => {
                    self.st.mirror_running = scrcpy::sc_active();
                    self.st.mirror_starting = scrcpy::sc_starting();
                    self.st.mirror_pairing = false;
                    match res {
                        Ok(msg) if msg == "cancelled" => {}
                        Ok(msg) => {
                            self.st.mirror_pair_code.clear();
                            if msg.contains(':') || msg.contains("_adb-tls-connect") {
                                self.st.mirror_show_pair_code = false;
                                self.st.mirror_show_ip_connect = false;
                            }
                            if let Some((ip, port)) = scrcpy::parse_ipv4_endpoint(&msg) {
                                self.st.mirror_ip = ip.clone();
                                self.st.mirror_pair_ip = ip;
                                self.st.mirror_port = port.to_string();
                            }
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
                            self.st.update_status = "Installer launched — closing Inex Link…".to_string();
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
                AsyncMsg::HomeStats(s) => self.st.sys_stats = s,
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
                AsyncMsg::AppIconReady(path, opt_px) => {
                    self.st.app_icon_pending.remove(&path);
                    let bmp = opt_px.and_then(|(w, h, px)| self.d2d.create_pbgra_bitmap(w, h, &px));
                    self.st.app_icon_bmps.insert(path, bmp);
                }
                AsyncMsg::ScannedAppsReady(list) => {
                    self.st.apps_scanning = false;
                    self.st.scanned_apps = list;
                }
            }
        }
        self.invalidate();
    }

    fn capture_bmp(&mut self, path: &std::path::Path) -> bool {
        unsafe {
            let hwnd = self.hwnd as HWND;
            let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(hwnd, &mut wr);
            let w = (wr.right - wr.left).max(1);
            let h = (wr.bottom - wr.top).max(1);
            let dc = GetDC(std::ptr::null_mut());
            if dc.is_null() {
                return false;
            }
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

    pub(super) fn run_verify_shots(&mut self, dir: &std::path::Path) {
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
            (Tab::Search, "light", "13_search_light.png"),
        ];
        let orig_mode = self.st.settings.theme_mode.clone();
        let orig_tb = self.st.settings.circle_search.on_screen_trigger;
        let orig_ah = self.st.settings.home.toolbar_auto_hide;
        let orig_sc = self.st.settings.home.shortcuts.clone();
        let orig_apps_on = self.st.settings.home.apps_enabled;
        let orig_pinned = self.st.settings.home.pinned_apps.clone();
        self.st.settings.circle_search.on_screen_trigger = true;
        self.st.settings.home.toolbar_auto_hide = true;
        self.st.settings.home.shortcuts = crate::modules::home_tools::BUILTIN_SHORTCUTS
            .iter()
            .map(|(k, _)| (*k).to_string())
            .collect();
        self.st.settings.home.apps_enabled = true;
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let dl = std::path::PathBuf::from(&profile).join("Downloads");
            if dl.is_dir() && self.st.settings.home.pinned_apps.is_empty() {
                self.st.settings.home.pinned_apps.push(crate::settings::PinnedApp {
                    label: "Downloads".to_string(),
                    path: dl.to_string_lossy().to_string(),
                    is_folder: true,
                });
            }
        }
        unsafe {
            let _ = windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                self.hwnd as _,
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
                0,
                0,
                0,
                0,
                windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                    | windows_sys::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW,
            );
        }
        for (tab, mode, fname) in shots {
            self.st.tab = tab;
            self.st.scroll_y = 0.0;
            self.st.settings.theme_mode = mode.to_string();
            self.st.refresh_theme();
            self.d2d.set_scale(self.scale);
            render::draw(&mut self.d2d, &mut self.st, self.win_w, self.win_h);
            let wait_start = std::time::Instant::now();
            loop {
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                self.drain_async();
                if self.st.app_icon_pending.is_empty()
                    || wait_start.elapsed() >= Duration::from_millis(1200)
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            std::thread::sleep(Duration::from_millis(60));
            render::draw(&mut self.d2d, &mut self.st, self.win_w, self.win_h);
            let _ = self.capture_bmp(&dir.join(fname));
        }
        let sample_qr = qrcode::QrCode::new(b"WIFI:T:ADB;S:nexus-verify;P:123456;;").ok().map(|c| {
            (
                c.width(),
                c.to_colors().into_iter().map(|p| p == qrcode::Color::Dark).collect::<Vec<bool>>(),
            )
        });
        if sample_qr.is_some() {
            self.st.tab = Tab::Scrcpy;
            self.st.scroll_y = 0.0;
            self.st.settings.theme_mode = "dark".to_string();
            self.st.mirror_qr = sample_qr;
            self.st.mirror_qr_msg = "Scan in Wireless debugging → Pair with QR".to_string();
            self.st.refresh_theme();
            self.d2d.set_scale(self.scale);
            render::draw(&mut self.d2d, &mut self.st, self.win_w, self.win_h);
            std::thread::sleep(Duration::from_millis(80));
            render::draw(&mut self.d2d, &mut self.st, self.win_w, self.win_h);
            let _ = self.capture_bmp(&dir.join("14_screen_mirror_qr.png"));
            self.st.mirror_qr = None;
            self.st.mirror_qr_msg.clear();
        }
        self.st.settings.theme_mode = orig_mode;
        self.st.settings.circle_search.on_screen_trigger = orig_tb;
        self.st.settings.home.toolbar_auto_hide = orig_ah;
        self.st.settings.home.shortcuts = orig_sc;
        self.st.settings.home.apps_enabled = orig_apps_on;
        self.st.settings.home.pinned_apps = orig_pinned;
        self.st.refresh_theme();
        crate::modules::circle_search::smart_popup::render_verify_shots(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::super::preferred_mirror_serial;
    use nexus_mirror_engine::DeviceInfo;

    fn dev(serial: &str, state: &str, is_wireless: bool) -> DeviceInfo {
        DeviceInfo { serial: serial.to_string(), state: state.to_string(), model: "Phone".to_string(), is_wireless }
    }

    #[test]
    fn preferred_mirror_serial_prioritizes_ready_usb_then_5555() {
        assert_eq!(preferred_mirror_serial(&[]), None);
        assert_eq!(preferred_mirror_serial(&[dev("RE608EL1", "unauthorized", false)]), None);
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
