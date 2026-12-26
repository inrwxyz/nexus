//! Lightweight lock-free event bus replacing Tauri's IPC event emitter.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_UI_EVENT: u32 = WM_APP + 21;
pub const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 22;
pub const WM_APP_TRAY: u32 = WM_APP + 23;
pub const WM_APP_REPAINT: u32 = WM_APP + 24;

#[derive(Debug, Clone)]
pub enum UiEvent {
    CompanionPairingChanged,
    ScrcpyStopped,
    UpdateAvailable(Box<crate::updater::UpdateCheck>),
    TriggerCircleSearch,
    OpenAddApp,
}

static UI_HWND: AtomicIsize = AtomicIsize::new(0);

fn queue() -> &'static Mutex<VecDeque<UiEvent>> {
    static Q: OnceLock<Mutex<VecDeque<UiEvent>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(VecDeque::with_capacity(32)))
}

pub fn register_ui_hwnd(hwnd: isize) {
    UI_HWND.store(hwnd, Ordering::SeqCst);
}

pub fn ui_hwnd() -> isize {
    UI_HWND.load(Ordering::SeqCst)
}

pub fn push(ev: UiEvent) {
    {
        let mut q = queue().lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= 128 {
            q.pop_front();
        }
        q.push_back(ev);
    }
    let hwnd = UI_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(hwnd as _, WM_APP_UI_EVENT, 0, 0);
        }
    }
}

pub fn drain() -> Vec<UiEvent> {
    let mut q = queue().lock().unwrap_or_else(|e| e.into_inner());
    q.drain(..).collect()
}

pub fn emit_companion_pairing_changed() {
    push(UiEvent::CompanionPairingChanged);
}

pub fn emit_scrcpy_stopped() {
    push(UiEvent::ScrcpyStopped);
}

pub fn emit_update_available(info: crate::updater::UpdateCheck) {
    push(UiEvent::UpdateAvailable(Box::new(info)));
}

pub fn emit_open_add_app() {
    push(UiEvent::OpenAddApp);
}

pub fn request_show_settings() {
    let hwnd = UI_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(hwnd as _, WM_APP_SHOW_SETTINGS, 0, 0);
        }
    }
}
