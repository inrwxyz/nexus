//! Embedded true-color UI icons, Windows Shell icon extraction, and safe pinned app/folder validation.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

use crate::ui::d2d::D2d;

/// Generous safety ceiling so Home & Slim Rail stay effectively unlimited while guarding corrupt JSON.
pub const MAX_PINNED_APPS: usize = 200;

/// Returns crisp 48x48 transparent PNG bytes embedded directly in the binary.
pub fn embedded_icon_png(id: &str) -> Option<&'static [u8]> {
    let bytes: &'static [u8] = match id {
        "notepad" => include_bytes!("../../icons/ui/notepad.png"),
        "cts" => include_bytes!("../../icons/ui/cts.png"),
        "bing" => include_bytes!("../../icons/ui/bing.png"),
        "calc" => include_bytes!("../../icons/ui/calc.png"),
        "shots" => include_bytes!("../../icons/ui/shots.png"),
        "snip" => include_bytes!("../../icons/ui/snip.png"),
        "recorder" => include_bytes!("../../icons/ui/recorder.png"),
        "calendar" => include_bytes!("../../icons/ui/calendar.png"),
        "taskmgr" => include_bytes!("../../icons/ui/taskmgr.png"),
        "trash" => include_bytes!("../../icons/ui/trash.png"),
        "drive" => include_bytes!("../../icons/ui/drive.png"),
        "bolt" => include_bytes!("../../icons/ui/bolt.png"),
        "music" => include_bytes!("../../icons/ui/music.png"),
        "search" => include_bytes!("../../icons/ui/search.png"),
        "apps" => include_bytes!("../../icons/ui/apps.png"),
        "folder" => include_bytes!("../../icons/ui/folder.png"),
        _ => return None,
    };
    Some(bytes)
}

pub fn decode_embedded_icon(d2d: &D2d, id: &str, px: u32) -> Option<ID2D1Bitmap> {
    let bytes = embedded_icon_png(id)?;
    d2d.decode_bitmap(bytes, px, px)
}

/// Validates a user-supplied app, Store app (`shell:AppsFolder\...`), or folder path for pinning:
/// strips surrounding quotes, verifies existence, and permits only directories, `.exe`, `.lnk`, or valid Store AUMIDs.
pub fn validate_pinned_path(raw: &str) -> Option<(String, String, bool)> {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }
    if crate::modules::smart_search::is_valid_apps_folder_target(trimmed) {
        let suffix = &trimmed[17..];
        let base = suffix
            .split('!')
            .next()
            .unwrap_or(suffix)
            .split('_')
            .next()
            .unwrap_or(suffix);
        let short = base.rsplit('.').next().unwrap_or(base).trim();
        let clean_label: String = if short.is_empty() { "App" } else { short }
            .chars()
            .take(24)
            .collect();
        return Some((trimmed.to_string(), clean_label, false));
    }
    let p = Path::new(trimmed);
    if !p.exists() {
        return None;
    }
    let is_folder = p.is_dir();
    if !is_folder {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !ext.eq_ignore_ascii_case("exe") && !ext.eq_ignore_ascii_case("lnk") {
            return None;
        }
    }
    let label = if is_folder {
        p.file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(trimmed)
    } else {
        p.file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(trimmed)
    };
    let clean_label: String = label.trim().chars().take(24).collect();
    Some((trimmed.to_string(), clean_label, is_folder))
}

/// Safely launches a pinned application (`.exe` / `.lnk` / `shell:AppsFolder\...`) or opens a pinned folder in Explorer.
pub fn launch_pinned_item(path: &str, is_folder: bool) {
    let trimmed = path.trim();
    if crate::modules::smart_search::is_valid_apps_folder_target(trimmed) {
        let _ = Command::new("explorer.exe").arg(trimmed).spawn();
        return;
    }
    let p = Path::new(trimmed);
    if !p.exists() {
        return;
    }
    if is_folder || trimmed.to_ascii_lowercase().ends_with(".lnk") {
        let _ = Command::new("explorer.exe").arg(trimmed).spawn();
        return;
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !ext.eq_ignore_ascii_case("exe") {
        return;
    }
    let mut cmd = Command::new(p);
    if let Some(parent) = p.parent().filter(|d| d.is_dir()) {
        cmd.current_dir(parent);
    }
    let _ = cmd.spawn();
}

// Serialize Shell icon calls on one STA worker: concurrent SHGetFileInfoW calls race inside shell32.
const MAX_ICON_WORKERS: usize = 1;

type IconBytes = (u32, u32, Vec<u8>);
type IconCacheMap = HashMap<String, Option<IconBytes>>;
type IconCallback = Box<dyn FnOnce(Option<IconBytes>) + Send + 'static>;

struct IconReq {
    path: String,
    smart_kind: Option<crate::modules::smart_search::SmartKind>,
    on_done: IconCallback,
}

struct IconWorkerState {
    queue: VecDeque<IconReq>,
    workers: usize,
}

fn shell_icon_cache() -> &'static Mutex<IconCacheMap> {
    static C: OnceLock<Mutex<IconCacheMap>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn icon_worker() -> &'static Mutex<IconWorkerState> {
    static W: OnceLock<Mutex<IconWorkerState>> = OnceLock::new();
    W.get_or_init(|| {
        Mutex::new(IconWorkerState {
            queue: VecDeque::new(),
            workers: 0,
        })
    })
}

struct WorkerGuard;

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        let mut st = icon_worker().lock().unwrap_or_else(|e| e.into_inner());
        st.workers = st.workers.saturating_sub(1);
    }
}

/// Schedules Shell icon extraction on a bounded LIFO background STA worker pool (never blocks UI threads).
pub fn request_shell_icon_async(
    path: String,
    smart_kind: Option<crate::modules::smart_search::SmartKind>,
    on_done: impl FnOnce(Option<IconBytes>) + Send + 'static,
) {
    let spawn_new = {
        let mut st = icon_worker().lock().unwrap_or_else(|e| e.into_inner());
        if st.queue.len() >= 512 {
            st.queue.pop_front();
        }
        st.queue.push_back(IconReq {
            path,
            smart_kind,
            on_done: Box::new(on_done),
        });
        if st.workers < MAX_ICON_WORKERS {
            st.workers += 1;
            true
        } else {
            false
        }
    };
    if spawn_new {
        std::thread::spawn(|| {
            let _guard = WorkerGuard;
            let com_ok = unsafe {
                windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                )
                .is_ok()
            };
            loop {
                let next = {
                    let mut st = icon_worker().lock().unwrap_or_else(|e| e.into_inner());
                    st.queue.pop_back()
                };
                let Some(req) = next else {
                    break;
                };
                let out = match req.smart_kind {
                    Some(kind) => crate::modules::smart_search::resolve_shell_icon_pbgra(&req.path, &kind),
                    None => extract_shell_icon_pbgra(&req.path),
                };
                (req.on_done)(out);
            }
            if com_ok {
                unsafe { windows::Win32::System::Com::CoUninitialize() };
            }
        });
    }
}

/// Extracts the real Windows Shell color icon for a `.exe`, `.lnk`, folder, or Store app (`shell:AppsFolder\...`).
/// Always call from a background worker thread (never inside `WM_PAINT`).
pub fn extract_shell_icon_pbgra(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    if crate::modules::smart_search::is_valid_apps_folder_target(trimmed) {
        return crate::modules::smart_search::resolve_shell_icon_pbgra(
            trimmed,
            &crate::modules::smart_search::SmartKind::App,
        );
    }
    let key = trimmed.to_ascii_lowercase();
    if let Ok(g) = shell_icon_cache().lock() {
        if let Some(hit) = g.get(&key) {
            return hit.clone();
        }
    }
    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    let extracted = unsafe {
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        let res = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || sfi.hIcon.is_null() {
            None
        } else {
            let icon = sfi.hIcon;
            let out = hicon_to_pbgra(icon);
            DestroyIcon(icon);
            out
        }
    };
    if let Ok(mut g) = shell_icon_cache().lock() {
        if g.len() > 300 {
            g.clear();
        }
        g.insert(key, extracted.clone());
    }
    extracted
}

unsafe fn hicon_to_pbgra(icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<(u32, u32, Vec<u8>)> {
    let mut info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(icon, &mut info) == 0 {
        return None;
    }
    let color_bmp = info.hbmColor;
    let mask_bmp = info.hbmMask;
    if color_bmp.is_null() {
        if !mask_bmp.is_null() {
            DeleteObject(mask_bmp as *mut _);
        }
        return None;
    }

    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(
        color_bmp as *mut _,
        std::mem::size_of::<BITMAP>() as i32,
        &mut bm as *mut _ as *mut _,
    ) == 0
        || bm.bmWidth <= 0
        || bm.bmHeight <= 0
    {
        DeleteObject(color_bmp as *mut _);
        if !mask_bmp.is_null() {
            DeleteObject(mask_bmp as *mut _);
        }
        return None;
    }

    let w = bm.bmWidth as u32;
    let h = bm.bmHeight as u32;
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w as i32;
    bi.bmiHeader.biHeight = -(h as i32); // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;

    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(std::ptr::null_mut() as HWND);
    let lines = GetDIBits(
        hdc,
        color_bmp,
        0,
        h,
        pixels.as_mut_ptr() as *mut _,
        &mut bi,
        DIB_RGB_COLORS,
    );

    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    if !has_alpha && !mask_bmp.is_null() {
        let mut mask_px = vec![0u8; (w * h * 4) as usize];
        let mlines = GetDIBits(
            hdc,
            mask_bmp,
            0,
            h,
            mask_px.as_mut_ptr() as *mut _,
            &mut bi,
            DIB_RGB_COLORS,
        );
        if mlines > 0 {
            for (px, mp) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(mask_px.as_chunks::<4>().0.iter()) {
                px[3] = if mp[0] > 127 { 0 } else { 255 };
            }
        }
    }

    ReleaseDC(std::ptr::null_mut() as HWND, hdc);
    DeleteObject(color_bmp as *mut _);
    if !mask_bmp.is_null() {
        DeleteObject(mask_bmp as *mut _);
    }

    if lines == 0 {
        return None;
    }

    // Premultiply RGB by alpha for Direct2D `D2D1_ALPHA_MODE_PREMULTIPLIED`.
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3] as f32 / 255.0;
        px[0] = (px[0] as f32 * a).round() as u8;
        px[1] = (px[1] as f32 * a).round() as u8;
        px[2] = (px[2] as f32 * a).round() as u8;
    }

    Some((w, h, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_true_color_icons_have_valid_png_headers() {
        let ids = [
            "notepad", "cts", "bing", "calc", "shots", "snip", "recorder", "calendar",
            "taskmgr", "trash", "drive", "bolt", "music", "search", "apps", "folder",
        ];
        for id in ids {
            let bytes = embedded_icon_png(id).unwrap_or_else(|| panic!("missing icon: {id}"));
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "bad PNG header for {id}");
        }
        assert!(embedded_icon_png("does_not_exist").is_none());
    }

    #[test]
    fn validate_pinned_path_allows_dirs_exe_lnk_and_blocks_scripts() {
        let dir = std::env::temp_dir();
        let dir_str = format!("\"{}\"", dir.display());
        let (clean, _, is_dir) = validate_pinned_path(&dir_str).expect("temp dir should validate");
        assert!(is_dir);
        assert!(!clean.starts_with('"'));

        let probe_bat = dir.join("inexlink_test_script.bat");
        let probe_exe = dir.join("inexlink_test_app.exe");
        let _ = std::fs::write(&probe_bat, "@echo off");
        let _ = std::fs::write(&probe_exe, b"MZ");
        assert!(validate_pinned_path(&probe_bat.to_string_lossy()).is_none());
        let (_, lbl, is_exe_dir) = validate_pinned_path(&probe_exe.to_string_lossy()).expect("exe should validate");
        assert!(!is_exe_dir);
        assert_eq!(lbl, "inexlink_test_app");
        let _ = std::fs::remove_file(&probe_bat);
        let _ = std::fs::remove_file(&probe_exe);

        // Valid Store / UWP AUMID target should pass cleanly; unsafe shell targets must fail.
        let (store_clean, store_lbl, store_dir) =
            validate_pinned_path(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
                .expect("Store app AUMID should validate");
        assert!(!store_dir);
        assert!(store_clean.starts_with("shell:AppsFolder\\"));
        assert!(!store_lbl.is_empty());
        assert!(validate_pinned_path(r"shell:AppsFolder\bad&cmd.exe").is_none());
    }
}
