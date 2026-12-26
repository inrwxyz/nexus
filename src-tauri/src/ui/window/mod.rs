//! Pure Win32 frameless Direct2D window, tray icon, resize/maximize, and event pump.

mod actions;
mod input;
mod verify;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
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
    TranslateMessage, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HTBOTTOM, HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IDC_ARROW,
    IDC_HAND, IDC_IBEAM, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, MF_STRING, MSG,
    NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXPADDEDBORDER, SM_CXSCREEN, SM_CYFRAME, SM_CYSCREEN,
    SWP_FRAMECHANGED, SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_EX_APPWINDOW,
    WS_EX_NOREDIRECTIONBITMAP, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
    WS_THICKFRAME,
};

use crate::engine;
use crate::events::{self, WM_APP_REPAINT, WM_APP_SHOW_SETTINGS, WM_APP_TRAY, WM_APP_UI_EVENT};
use crate::modules::{circle_search, scrcpy};
use crate::settings::{self, AuraSettings};
use crate::ui::d2d::D2d;
use crate::ui::render;
use crate::ui::state::{HitAction, Tab, TextFocus, UiState};
use crate::updater;
use crate::voice;
use crate::MIC_MUTED;

pub(super) const TIMER_ANIM: usize = 1;
pub(super) const TIMER_TOAST: usize = 2;
pub(super) const TIMER_QR_POLL: usize = 3;
pub(super) const TIMER_VOICE_RESET: usize = 4;
pub(super) const TIMER_HOME_STATS: usize = 5;
pub(super) const TIMER_BOOST_SPIN: usize = 6;
const TRAY_ID: u32 = 1;
const MENU_SETTINGS: usize = 1001;
const MENU_MUTE: usize = 1002;
const MENU_QUIT: usize = 1003;

const WM_APP_ASYNC_DONE: u32 = WM_APP_REPAINT + 1;

const MIN_W: f32 = 900.0;
const MIN_H: f32 = 720.0;
const DEFAULT_W: f32 = 900.0;
const DEFAULT_H: f32 = 720.0;
const RESIZE_BORDER: i32 = 6;

pub(super) enum AsyncMsg {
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

pub(super) fn async_queue() -> &'static Mutex<Vec<AsyncMsg>> {
    static Q: OnceLock<Mutex<Vec<AsyncMsg>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

pub(super) fn post_async(hwnd: isize, msg: AsyncMsg) {
    async_queue().lock().unwrap_or_else(|e| e.into_inner()).push(msg);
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

pub(super) struct WindowCtx {
    pub hwnd: isize,
    pub d2d: D2d,
    pub st: UiState,
    pub shared_settings: Arc<Mutex<AuraSettings>>,
    pub scale: f32,
    pub win_w: f32,
    pub win_h: f32,
    pub tray_added: bool,
    pub verify_dir: Option<PathBuf>,
}

impl WindowCtx {
    pub(super) fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd as _, std::ptr::null(), 0);
        }
    }

    pub(super) fn show_toast(&mut self, msg: impl Into<String>) {
        self.st.toast = Some(msg.into());
        unsafe {
            let _ = SetTimer(self.hwnd as _, TIMER_TOAST, 2200, None);
        }
        self.invalidate();
    }

    pub(super) fn sync_anim_timer(&self) {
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

    pub(super) fn refresh_home_stats(&self, include_temp: bool) {
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            let stats = crate::modules::home_tools::collect_system_stats(include_temp);
            post_async(hwnd, AsyncMsg::HomeStats(stats));
        });
    }

    pub(super) fn ensure_favicons_requested(&mut self) {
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

    /// Configures native DWM frame attributes only (opaque anodized metal needs zero SWCA blur).
    pub(super) fn apply_dwm_caption(&self) {
        let dark: i32 = if self.st.theme.is_light { 0 } else { 1 };
        let no_round: i32 = 1; // DWMWCP_DONOTROUND keeps sharp square outer corners.
        let border_none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE removes the OS white outline.
        unsafe {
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
        }
    }

    pub(super) fn persist_settings(&mut self) {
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
        self.st.mirror_running = scrcpy::sc_active();
        self.st.mirror_starting = scrcpy::sc_starting();
        let _ = crate::trackpad::push_udp_to_phone("{\"type\":\"status_sync\"}");
        let cs = circle_search::get_circle_search_status();
        self.st.cs_registered = cs.hotkey_registered;
        self.st.cs_hotkey_err = cs.hotkey_error;
        self.st.refresh_theme();
        self.apply_dwm_caption();
        self.sync_anim_timer();
    }

    pub(super) fn refresh_devices(&mut self) {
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

    pub(super) fn save_and_live_update_mirror(&mut self) {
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

    pub(super) fn handle_show_from_tray(&mut self) {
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
        self.st.mirror_starting = scrcpy::sc_starting();
        self.st.is_maximized = unsafe { IsZoomed(self.hwnd as _) != 0 };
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

    fn show_tray_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let s1 = to_wide("Inex Link Settings");
            let mute_lbl = if MIC_MUTED.load(Ordering::SeqCst) {
                "Unmute Microphone (Muted)"
            } else {
                "Mute Microphone"
            };
            let s2 = to_wide(mute_lbl);
            let s3 = to_wide("Quit Inex Link");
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
            nid.hIcon = load_app_icon(16);
            let tip = to_wide("Inex Link - Ambient Voice Automation");
            let copy_len = tip.len().min(nid.szTip.len());
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
            if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
                self.tray_added = true;
            }
        }
    }

    pub(super) fn remove_tray_icon(&mut self) {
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
}

pub(super) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(super) fn preferred_mirror_serial(devices: &[nexus_mirror_engine::DeviceInfo]) -> Option<String> {
    devices
        .iter()
        .filter(|d| d.state == "device")
        .min_by_key(|d| (d.is_wireless, !d.serial.ends_with(":5555")))
        .map(|d| d.serial.clone())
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
        let cls = to_wide("InexLinkMainWindowD2D");
        let title = to_wide("Inex Link");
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
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME,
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
        let ctx = Box::new(WindowCtx {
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

        let mut ctx = ctx;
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
                (*mmi).ptMinTrackSize.x = (MIN_W * ctx.scale).round() as i32;
                (*mmi).ptMinTrackSize.y = (MIN_H * ctx.scale).round() as i32;
            }
            0
        }
        WM_NCHITTEST => {
            let sx = (lparam & 0xFFFF) as i16 as i32;
            let sy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(hwnd, &mut wr);
            if IsZoomed(hwnd) == 0 {
                let b = (RESIZE_BORDER as f32 * ctx.scale).round() as i32;
                let left = sx < wr.left + b;
                let right = sx >= wr.right - b;
                let top = sy < wr.top + b;
                let bottom = sy >= wr.bottom - b;
                if top && left { return HTTOPLEFT as isize; }
                if top && right { return HTTOPRIGHT as isize; }
                if bottom && left { return HTBOTTOMLEFT as isize; }
                if bottom && right { return HTBOTTOMRIGHT as isize; }
                if left { return HTLEFT as isize; }
                if right { return HTRIGHT as isize; }
                if top { return HTTOP as isize; }
                if bottom { return HTBOTTOM as isize; }
            }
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
                SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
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
            ctx.st.is_maximized = IsZoomed(hwnd) != 0;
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
                ) && ctx.st.hits.iter().any(|(r, a)| r.contains(ctx.st.mx, ctx.st.my) && matches!(a, HitAction::FocusInput(_)))
                {
                    IDC_IBEAM
                } else if over_hit {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(LoadCursorW(std::ptr::null_mut(), cur));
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
            if let Some((_, act)) = ctx.st.hits.iter().rev().find(|(r, _)| r.contains(lx, ly)).cloned() {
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
            if let Some((_, focus_kind)) = ctx.st.input_rects.iter().rev().find(|(r, _)| r.contains(lx, ly)).cloned() {
                ctx.st.focus = focus_kind;
                ctx.invalidate();
                ctx.show_input_context_menu();
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            if ctx.st.home_show_app_modal && ctx.st.home_app_modal_tab == 0 {
                if delta < 0.0 {
                    ctx.st.apps_modal_scroll = ctx.st.apps_modal_scroll.saturating_add(2);
                } else {
                    ctx.st.apps_modal_scroll = ctx.st.apps_modal_scroll.saturating_sub(2);
                }
            } else {
                ctx.st.scroll_y = (ctx.st.scroll_y - delta * 42.0).clamp(0.0, ctx.st.max_scroll);
            }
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
                if ctx.st.tab == Tab::Voice && ctx.st.settings.module_enabled("voice") && !ctx.st.mic_muted {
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
                let done = ctx.st.home_boost_start.map(|t0| t0.elapsed().as_secs_f32() >= 1.25).unwrap_or(true);
                if ctx.st.home_boosting && !done {
                    ctx.st.home_boost_spin += 0.22;
                    ctx.invalidate();
                } else {
                    ctx.st.home_boosting = false;
                    ctx.st.home_boost_start = None;
                    ctx.st.home_boost_spin = 0.0;
                    let _ = KillTimer(hwnd, TIMER_BOOST_SPIN);
                    if !ctx.st.home_boost_note.is_empty() {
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
