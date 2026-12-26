#![windows_subsystem = "windows"]

pub mod app_launcher;
pub mod audio_native;
pub mod audio_switch;
pub mod brightness;
pub mod browser;
pub mod browser_tabs;
pub mod clipboard_sync;
pub mod companion;
pub mod engine;
pub mod events;
pub mod executor;
pub mod file_search;
pub mod input;
pub mod island_bridge;
pub mod media_native;
pub mod modules;
pub mod native_cmds;
pub mod pill;
pub mod remote_terminal;
pub mod runtime;
pub mod safety;
pub mod screenshot;
pub mod server;
pub mod settings;
pub mod sound;
pub mod spotify;
pub mod trackpad;
pub mod ui;
pub mod updater;
pub mod vocab;
pub mod voice;
pub mod volume;
pub mod wake_word;
pub mod window_mgr;
pub mod youtube;

pub use std::io;
pub use std::os::windows::process::CommandExt;
pub use std::process::Command;
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub use app_launcher::*;
pub use engine::*;
pub use executor::*;
pub use file_search::*;
pub use input::*;
pub use island_bridge::*;
pub use vocab::*;
pub use volume::*;
pub use wake_word::*;
pub use window_mgr::*;
pub(crate) use spotify::SP_SESSION;
pub(crate) use youtube::YT_SESSION;

// Win32 re-exports for sibling modules
pub use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
pub use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
pub use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
pub use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VK_ESCAPE,
};
pub use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    PostMessageW, SetCursorPos, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_OWNER,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, WM_CLOSE, WS_EX_TOOLWINDOW,
};

use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, Arc, Mutex};
use std::time::Duration;

pub static MIC_MUTED: AtomicBool = AtomicBool::new(false);

fn ensure_single_instance(is_silent: bool) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

    let name: Vec<u16> = "Local\\InexLinkDirect2DSingleInstance\0".encode_utf16().collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if !is_silent {
            let cls: Vec<u16> = "InexLinkMainWindowD2D\0".encode_utf16().collect();
            let existing = unsafe { FindWindowW(cls.as_ptr(), std::ptr::null()) };
            if !existing.is_null() {
                unsafe {
                    let _ = PostMessageW(existing, events::WM_APP_SHOW_SETTINGS, 0, 0);
                }
            }
        }
        unsafe {
            CloseHandle(handle);
        }
        return false;
    }
    // Intentionally leak mutex handle for process lifetime so OS holds lock until exit.
    true
}

fn main() {
    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(appID: *const u16) -> i32;
    }
    let app_id: Vec<u16> = "com.inrwxyz.inexlink\0".encode_utf16().collect();
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr());
    }

    let args: Vec<String> = std::env::args().collect();
    let verify_dir: Option<PathBuf> = args
        .windows(2)
        .find(|w| w[0] == "--verify-shots")
        .map(|w| PathBuf::from(&w[1]));

    let is_silent = args
        .iter()
        .any(|a| a == "--silent" || a == "--daemon" || a == "--autostart");
    settings::set_autostart_boot(is_silent);

    if verify_dir.is_none() && !ensure_single_instance(is_silent) {
        return;
    }

    if is_silent {
        let cls: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let mut waited_shell = false;
        for _ in 0..16 {
            let hwnd = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
                    cls.as_ptr(),
                    std::ptr::null(),
                )
            };
            if !hwnd.is_null() {
                if waited_shell {
                    std::thread::sleep(Duration::from_secs(1));
                }
                break;
            }
            waited_shell = true;
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    let settings_state = Arc::new(Mutex::new(settings::load_settings()));
    let initial = settings_state.lock().unwrap().clone();

    if verify_dir.is_none() {
        let launch_on = initial.launch_at_login;
        std::thread::spawn(move || {
            settings::apply_launch_at_login(launch_on);
        });

        server::start_server(settings_state.clone());
        companion::warm_up();
        trackpad::start_trackpad_listener(settings_state.clone());
        modules::circle_search::bind_shared_settings(settings_state.clone());
        modules::circle_search::init(&initial);
        modules::scrcpy::sync_with_settings(&initial);

        if initial.auto_updater {
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(6));
                let res = updater::check_latest_release();
                if res.available && !res.latest_version.is_empty() {
                    events::emit_update_available(res);
                }
            });
        }

        let sc_voice = settings_state.clone();
        std::thread::spawn(move || {
            start_voice_engine(sc_voice);
        });
    }

    ui::run_native_ui(settings_state, is_silent, verify_dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_words_extract_cleanly_for_all_options() {
        assert_eq!(
            extract_command("Hey Nexus open chrome", true, "nexus").as_deref(),
            Some("open chrome")
        );
        assert_eq!(extract_command("nexus", true, "nexus").as_deref(), Some(""));
        assert_eq!(
            extract_command("ok nexas pause", true, "nexus").as_deref(),
            Some("pause")
        );
        assert_eq!(
            extract_command("Hey Jarvis open chrome", true, "jarvis").as_deref(),
            Some("open chrome")
        );
        assert_eq!(
            extract_command("Jarvish", true, "jarvis").as_deref(),
            Some("")
        );
        assert_eq!(
            extract_command("hey service lock pc", true, "jarvis").as_deref(),
            Some("lock pc")
        );
        assert_eq!(
            extract_command("Hey Nova volume up", true, "nova").as_deref(),
            Some("volume up")
        );
        assert_eq!(
            extract_command("ok nova pause", true, "nova").as_deref(),
            Some("pause")
        );
        assert_eq!(extract_command("nova", true, "nova").as_deref(), Some(""));
        assert_eq!(extract_command("tell me about chrome", true, "nova"), None);
    }

    #[test]
    fn search_routing_uses_browser_by_default_and_handles_explicit_browser() {
        assert_eq!(
            parse_search_intent_with_state("search weather in dhaka", false, false, false),
            Some(("google".to_string(), "weather in dhaka".to_string()))
        );
        assert_eq!(
            parse_search_intent_with_state("search lofi beats", true, false, false),
            Some(("google".to_string(), "lofi beats".to_string()))
        );
        assert_eq!(
            parse_search_intent_with_state("in this browser search rust lang", false, true, false),
            Some(("active_browser".to_string(), "rust lang".to_string()))
        );
        assert_eq!(
            parse_search_intent_with_state("search github on brave", false, true, false),
            Some(("brave".to_string(), "github".to_string()))
        );
        assert_eq!(
            parse_search_intent_with_state("search lofi beats on youtube", false, true, false),
            Some(("youtube".to_string(), "lofi beats".to_string()))
        );
        assert_eq!(
            parse_search_intent_with_state("search lofi beats on spotify", false, true, false),
            Some(("spotify".to_string(), "lofi beats".to_string()))
        );
    }
}
