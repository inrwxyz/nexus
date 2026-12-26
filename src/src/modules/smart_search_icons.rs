//! Windows Shell icon extraction (`SIIGBF_ICONONLY`) and safe launch helpers for Smart Search.

use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use super::{open_url_in_browser, SmartItem, SmartKind};

pub fn is_valid_apps_folder_target(clean: &str) -> bool {
    if clean.len() <= 17 || !clean[..17].eq_ignore_ascii_case("shell:AppsFolder\\") {
        return false;
    }
    let suffix = &clean[17..];
    !suffix.is_empty()
        && !suffix.contains("..")
        && !suffix
            .chars()
            .any(|c| matches!(c, '\0' | '\r' | '\n' | '"' | '&' | '|' | ';' | '<' | '>'))
}

fn icon_cache_key(path: &str, kind: &SmartKind) -> String {
    match kind {
        SmartKind::App => format!("app:{}", path.to_ascii_lowercase()),
        SmartKind::Folder => "folder:default".to_string(),
        SmartKind::File => {
            let ext = Path::new(path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "exe" | "lnk" | "ico" | "url") {
                format!("path:{}", path.to_ascii_lowercase())
            } else if !ext.is_empty() {
                format!("ext:.{ext}")
            } else {
                "file:default".to_string()
            }
        }
        _ => String::new(),
    }
}

type IconCacheMap = std::collections::HashMap<String, Option<(u32, u32, Vec<u8>)>>;

fn icon_cache() -> &'static Mutex<IconCacheMap> {
    static C: OnceLock<Mutex<IconCacheMap>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Extracts a high-res 48x48 premultiplied BGRA icon via Windows Shell (`IShellItemImageFactory`,
/// `SIIGBF_ICONONLY` to avoid out-of-proc thumbnail cache RPC stalls).
pub fn resolve_shell_icon_pbgra(path: &str, kind: &SmartKind) -> Option<(u32, u32, Vec<u8>)> {
    let key = icon_cache_key(path, kind);
    if key.is_empty() || path.trim().is_empty() {
        return None;
    }
    if let Ok(g) = icon_cache().lock() {
        if let Some(hit) = g.get(&key) {
            return hit.clone();
        }
    }
    let extracted = extract_shell_item_pbgra(path, 48);
    if let Ok(mut g) = icon_cache().lock() {
        if g.len() > 300 {
            g.clear();
        }
        g.insert(key, extracted.clone());
    }
    extracted
}

fn extract_shell_item_pbgra(parsing_path: &str, size: i32) -> Option<(u32, u32, Vec<u8>)> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_ICONONLY,
    };

    let wide: Vec<u16> = parsing_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let res = (|| -> Option<(u32, u32, Vec<u8>)> {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
            let factory: IShellItemImageFactory = item.cast().ok()?;
            let sz = SIZE { cx: size, cy: size };
            let hbmp = factory
                .GetImage(sz, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
                .ok()?;

            let mut bm = BITMAP::default();
            let got = GetObjectW(hbmp.into(), std::mem::size_of::<BITMAP>() as i32, Some((&mut bm as *mut BITMAP).cast()));
            let out = if got != 0 && bm.bmWidth > 0 && bm.bmHeight > 0 && bm.bmWidth <= 256 && bm.bmHeight <= 256 {
                let w = bm.bmWidth as u32;
                let h = bm.bmHeight as u32;
                let dc = CreateCompatibleDC(None);
                if dc.is_invalid() {
                    None
                } else {
                    let mut bi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: w as i32,
                            biHeight: -(h as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut px = vec![0u8; (w * h * 4) as usize];
                    let lines = GetDIBits(dc, hbmp, 0, h, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
                    let _ = DeleteDC(dc);
                    if lines > 0 {
                        if px.as_chunks::<4>().0.iter().all(|c| c[3] == 0) {
                            for c in px.as_chunks_mut::<4>().0 {
                                c[3] = 255;
                            }
                        } else {
                            for c in px.as_chunks_mut::<4>().0 {
                                let a = c[3] as u16;
                                c[0] = ((c[0] as u16 * a) / 255) as u8;
                                c[1] = ((c[1] as u16 * a) / 255) as u8;
                                c[2] = ((c[2] as u16 * a) / 255) as u8;
                            }
                        }
                        Some((w, h, px))
                    } else {
                        None
                    }
                }
            } else {
                None
            };
            let _ = DeleteObject(hbmp.into());
            out
        })();
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

pub fn launch_item(item: &SmartItem) -> bool {
    launch_item_in(item, "")
}

pub fn launch_item_in(item: &SmartItem, browser_id: &str) -> bool {
    match item.kind {
        SmartKind::Math => {
            crate::modules::circle_search::copy_circle_text(item.target.clone());
            true
        }
        SmartKind::Web => open_url_in_browser(&item.target, browser_id),
        SmartKind::App => {
            let clean = item.target.trim();
            if is_valid_apps_folder_target(clean) || Path::new(clean).exists() {
                Command::new("explorer.exe").arg(clean).spawn().is_ok()
            } else {
                false
            }
        }
        SmartKind::Folder | SmartKind::File => {
            let clean = item.target.trim();
            if Path::new(clean).exists() {
                Command::new("explorer.exe").arg(clean).spawn().is_ok()
            } else {
                false
            }
        }
    }
}
