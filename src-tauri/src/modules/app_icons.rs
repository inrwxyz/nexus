//! Embedded true-color UI icons, Windows Shell icon extraction, and safe pinned app/folder validation.

use std::path::Path;
use std::process::Command;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

use crate::ui::d2d::D2d;

pub const MAX_PINNED_APPS: usize = 12;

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

/// Validates a user-supplied app or folder path for pinning:
/// strips surrounding quotes, verifies existence, and permits only directories, `.exe`, or `.lnk`.
pub fn validate_pinned_path(raw: &str) -> Option<(String, String, bool)> {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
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

/// Safely launches a pinned application (`.exe` / `.lnk`) or opens a pinned folder in Explorer.
pub fn launch_pinned_item(path: &str, is_folder: bool) {
    let p = Path::new(path);
    if !p.exists() {
        return;
    }
    if is_folder || path.to_ascii_lowercase().ends_with(".lnk") {
        let _ = Command::new("explorer.exe").arg(path).spawn();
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

/// Extracts the real Windows Shell color icon for a `.exe`, `.lnk`, or folder as premultiplied BGRA.
pub fn extract_shell_icon_pbgra(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        let res = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || sfi.hIcon.is_null() {
            return None;
        }
        let icon = sfi.hIcon;
        let out = hicon_to_pbgra(icon);
        DestroyIcon(icon);
        out
    }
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
    }
}
