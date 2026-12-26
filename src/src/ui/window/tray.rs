//! System tray icon, native tray menu, DWM window chrome, and tray-residency helpers.

use std::sync::atomic::Ordering;
use std::time::Duration;

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    ExtractIconExW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, DestroyWindow, GetCursorPos, KillTimer,
    LoadImageW, PostQuitMessage, SetForegroundWindow, ShowWindow, TrackPopupMenu, HICON,
    IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, MF_STRING, SW_HIDE, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD,
};

use super::{to_wide, WindowCtx, TIMER_ANIM};
use crate::events::WM_APP_TRAY;
use crate::modules::scrcpy;
use crate::ui::state::HitAction;
use crate::MIC_MUTED;

const TRAY_ID: u32 = 1;
const MENU_SETTINGS: usize = 1001;
const MENU_MUTE: usize = 1002;
const MENU_QUIT: usize = 1003;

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

pub(super) fn load_app_icon(size: i32) -> HICON {
    let Ok(exe) = std::env::current_exe() else {
        return std::ptr::null_mut();
    };
    let wpath = to_wide(&exe.to_string_lossy());
    let mut big = std::ptr::null_mut();
    let mut small = std::ptr::null_mut();
    let count = unsafe { ExtractIconExW(wpath.as_ptr(), 0, &mut big, &mut small, 1) };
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
            unsafe {
                let _ = DestroyIcon(big);
            }
        }
        small
    } else {
        if !small.is_null() {
            unsafe {
                let _ = DestroyIcon(small);
            }
        }
        big
    }
}

impl WindowCtx {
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

    pub(super) fn show_tray_menu(&mut self) {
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

    pub(super) fn add_tray_icon(&mut self) {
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
