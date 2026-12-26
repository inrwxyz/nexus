//! Edge-docking toolbar layout, snapping, DPI monitor scaling, and DWM chrome helpers.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, SystemParametersInfoW, SPI_GETWORKAREA};

use super::{HitZone, ToolbarConfig, ToolbarHit, BAR_H_TOP, BAR_W, PILL_LENGTH, PILL_THICKNESS};
use crate::modules::home_tools;

pub fn snap_to_nearest_edge(cx: i32, cy: i32, work: RECT) -> (&'static str, f32) {
    let d_left = (cx - work.left).abs();
    let d_right = (work.right - cx).abs();
    let d_top = (cy - work.top).abs();
    let w = (work.right - work.left).max(1) as f32;
    let h = (work.bottom - work.top).max(1) as f32;
    if d_top <= d_left && d_top <= d_right {
        ("top", ((cx - work.left) as f32 / w).clamp(0.08, 0.92))
    } else if d_left <= d_right {
        ("left", ((cy - work.top) as f32 / h).clamp(0.08, 0.92))
    } else {
        ("right", ((cy - work.top) as f32 / h).clamp(0.08, 0.92))
    }
}

pub(super) fn current_work_area(pt: POINT) -> RECT {
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            mi.rcWork
        } else {
            let mut work: RECT = std::mem::zeroed();
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                &mut work as *mut RECT as *mut c_void,
                0,
            );
            work
        }
    }
}

pub(super) fn active_links(cfg: &ToolbarConfig) -> Vec<(String, String)> {
    if !cfg.quick_links_enabled {
        return Vec::new();
    }
    cfg.quick_links.iter().take(3).cloned().collect()
}

pub(super) fn ease_out_cubic(t: f32) -> f32 {
    let c = 1.0 - t.clamp(0.0, 1.0);
    1.0 - c * c * c
}

pub(super) unsafe fn apply_chrome_style(hwnd: HWND, is_light: bool, _as_pill: bool) {
    let dark: i32 = if is_light { 0 } else { 1 };
    let corner_pref: i32 = 1;
    let border_col: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE: zero gap against monitor edge
    let _ = DwmSetWindowAttribute(
        hwnd as _,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let _ = DwmSetWindowAttribute(
        hwnd as _,
        33,
        &corner_pref as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let _ = DwmSetWindowAttribute(
        hwnd as _,
        34,
        &border_col as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );
}

pub(super) fn compute_layout(cfg: &ToolbarConfig, as_pill: bool) -> (f32, f32, Vec<HitZone>) {
    let is_top = cfg.edge == "top";
    if as_pill {
        return if is_top {
            (PILL_LENGTH, PILL_THICKNESS, Vec::new())
        } else {
            (PILL_THICKNESS, PILL_LENGTH, Vec::new())
        };
    }

    let links = active_links(cfg);
    let extra_sc: Vec<String> = cfg
        .shortcuts
        .iter()
        .filter(|id| id.as_str() != "cts")
        .take(home_tools::MAX_SHORTCUTS)
        .cloned()
        .collect();
    if is_top {
        let mut hz = Vec::new();
        let mut cx = 8.0f32;
        hz.push(HitZone { x: cx, y: 5.0, w: 40.0, h: 40.0, kind: ToolbarHit::Orb });
        cx += 44.0 + 42.0 + 42.0 + 12.0;
        hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::Shortcut("cts".to_string()) });
        cx += 33.0;
        hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::MusicSearch });
        cx += 33.0;
        if cfg.apps_enabled {
            hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::AppsLauncher });
            cx += 33.0;
        }
        if !extra_sc.is_empty() {
            cx += 9.0;
        }
        for id in &extra_sc {
            hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::Shortcut(id.clone()) });
            cx += 33.0;
        }
        if !links.is_empty() {
            cx += 10.0;
            for i in 0..links.len() {
                hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::QuickLink(i) });
                cx += 33.0;
            }
        }
        cx += 10.0;
        hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::SmartSearch });
        cx += 34.0;
        hz.push(HitZone { x: cx, y: 8.0, w: 28.0, h: 34.0, kind: ToolbarHit::Menu });
        cx += 34.0;
        (cx, BAR_H_TOP, hz)
    } else {
        let mut hz = Vec::new();
        let mut cy = 10.0f32;
        hz.push(HitZone { x: 7.0, y: cy, w: 40.0, h: 40.0, kind: ToolbarHit::Orb });
        cy += 46.0 + 62.0 + 10.0;
        hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::Shortcut("cts".to_string()) });
        cy += 33.0;
        hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::MusicSearch });
        cy += 33.0;
        if cfg.apps_enabled {
            hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::AppsLauncher });
            cy += 33.0;
        }
        if !extra_sc.is_empty() {
            cy += 9.0;
        }
        for id in &extra_sc {
            hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::Shortcut(id.clone()) });
            cy += 33.0;
        }
        if !links.is_empty() {
            cy += 11.0;
            for i in 0..links.len() {
                hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::QuickLink(i) });
                cy += 33.0;
            }
        }
        cy += 11.0;
        hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::SmartSearch });
        cy += 33.0;
        hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 24.0, kind: ToolbarHit::Menu });
        cy += 30.0;
        (BAR_W, cy, hz)
    }
}

pub(super) fn compute_pos(work: RECT, edge: &str, offset: f32, ww: i32, wh: i32, slide_t: f32, as_pill: bool) -> (i32, i32) {
    let e = ease_out_cubic(slide_t);
    let work_w = (work.right - work.left).max(1) as f32;
    let work_h = (work.bottom - work.top).max(1) as f32;

    if as_pill {
        return match edge {
            "top" => {
                let cx = work.left + (work_w * offset).round() as i32;
                ((cx - ww / 2).clamp(work.left, (work.right - ww).max(work.left)), work.top)
            }
            "left" => {
                let cy = work.top + (work_h * offset).round() as i32;
                (work.left, (cy - wh / 2).clamp(work.top, (work.bottom - wh).max(work.top)))
            }
            _ => {
                let cy = work.top + (work_h * offset).round() as i32;
                (work.right - ww, (cy - wh / 2).clamp(work.top, (work.bottom - wh).max(work.top)))
            }
        };
    }

    match edge {
        "top" => {
            let cx = work.left + (work_w * offset).round() as i32;
            let x = (cx - ww / 2).clamp(work.left, (work.right - ww).max(work.left));
            let tucked_y = work.top - wh;
            let open_y = work.top;
            (x, tucked_y + ((open_y - tucked_y) as f32 * e).round() as i32)
        }
        "left" => {
            let cy = work.top + (work_h * offset).round() as i32;
            let y = (cy - wh / 2).clamp(work.top, (work.bottom - wh).max(work.top));
            let tucked_x = work.left - ww;
            let open_x = work.left;
            (tucked_x + ((open_x - tucked_x) as f32 * e).round() as i32, y)
        }
        _ => {
            let cy = work.top + (work_h * offset).round() as i32;
            let y = (cy - wh / 2).clamp(work.top, (work.bottom - wh).max(work.top));
            let tucked_x = work.right;
            let open_x = work.right - ww;
            (tucked_x + ((open_x - tucked_x) as f32 * e).round() as i32, y)
        }
    }
}

pub(super) fn monitor_scale_for_hwnd(hwnd: HWND, fallback: f32) -> f32 {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        let pt = if GetWindowRect(hwnd, &mut rc) != 0 {
            POINT { x: (rc.left + rc.right) / 2, y: (rc.top + rc.bottom) / 2 }
        } else {
            POINT { x: 0, y: 0 }
        };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut dx: u32 = 0;
        let mut dy: u32 = 0;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx > 0 {
            return (dx as f32 / 96.0).clamp(0.75, 3.0);
        }
        let wd = GetDpiForWindow(hwnd);
        if wd > 0 {
            return (wd as f32 / 96.0).clamp(0.75, 3.0);
        }
        if fallback.is_finite() && fallback >= 0.75 { fallback } else { 1.0 }
    }
}
