//! Direct2D rendering, DWM chrome, and positioning for the Smart Search popup flyout.

use std::collections::{HashMap, HashSet};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE};

use super::{
    ensure_icon, pstate, ARROW_BTN_W, ARROW_BTN_X, CONTROLS_END_X, ICON_BTN_W, ICON_BTN_X,
    INPUT_H, MAX_ROWS, POP_GFX, POP_W, ROW_H,
};
use crate::modules::smart_search::{self, SmartKind};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::theme::{Rgba, Theme};

pub(super) unsafe fn apply_popup_chrome(hwnd: HWND, is_light: bool) {
    let dark: i32 = if is_light { 0 } else { 1 };
    let round_pref: i32 = 2;
    let border_col: u32 = if is_light { 0x00C8_C8C8 } else { 0x0038_3838 };
    let _ = DwmSetWindowAttribute(
        hwnd as _,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark as *const i32 as *const _,
        4,
    );
    let _ = DwmSetWindowAttribute(hwnd as _, 33, &round_pref as *const i32 as *const _, 4);
    let _ = DwmSetWindowAttribute(hwnd as _, 34, &border_col as *const u32 as *const _, 4);
}

pub(super) fn popup_logical_height(show_browsers: bool, browser_count: usize, item_count: usize) -> f32 {
    let rows = if show_browsers {
        browser_count.min(MAX_ROWS)
    } else {
        item_count.min(MAX_ROWS)
    };
    if rows == 0 {
        INPUT_H
    } else {
        INPUT_H + 5.0 + rows as f32 * ROW_H
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn calc_pos(
    edge: &str,
    ax: i32,
    ay: i32,
    aw: i32,
    ah: i32,
    scale: f32,
    pw: i32,
    ph: i32,
) -> (i32, i32) {
    let gap = (10.0 * scale).round().clamp(7.0, 10.0) as i32;
    let input_h_px = (INPUT_H * scale).round() as i32;
    let work = unsafe {
        let hmon = MonitorFromPoint(POINT { x: ax, y: ay }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 }
        }
    };
    let (raw_x, raw_y) = match edge {
        "top" => (ax + (aw - pw) / 2, ay + ah + gap),
        "left" => (ax + aw + gap, ay + (ah - input_h_px) / 2),
        _ => (ax - pw - gap, ay + (ah - input_h_px) / 2),
    };
    let x = raw_x.clamp(work.left + 4, (work.right - pw - 4).max(work.left + 4));
    let y = raw_y.clamp(work.top + 4, (work.bottom - ph - 4).max(work.top + 4));
    (x, y)
}

pub(super) unsafe fn redraw(hwnd: HWND) {
    let (
        edge,
        ax,
        ay,
        aw,
        ah,
        scale,
        is_light,
        active_browser,
        browser_mode,
        show_browsers,
        browsers,
        query,
        items,
        sel,
        hover,
    ) = {
        let s = pstate().lock().unwrap();
        (
            s.edge.clone(),
            s.anchor_x,
            s.anchor_y,
            s.anchor_w,
            s.anchor_h,
            s.scale,
            s.is_light,
            s.active_browser.clone(),
            s.browser_mode,
            s.show_browsers,
            s.browsers.clone(),
            s.query.clone(),
            s.items.clone(),
            s.sel,
            s.hover,
        )
    };
    let lh = popup_logical_height(show_browsers, browsers.len(), items.len());
    let pw = (POP_W * scale).round().max(1.0) as i32;
    let ph = (lh * scale).round().max(1.0) as i32;
    let (px, py) = calc_pos(&edge, ax, ay, aw, ah, scale, pw, ph);

    POP_GFX.with(|cell| {
        let mut opt = cell.borrow_mut();
        if opt.is_none() {
            if let Ok(d2d) = D2d::new(hwnd as isize, pw as u32, ph as u32) {
                apply_popup_chrome(hwnd, is_light);
                *opt = Some((d2d, pw, ph, HashMap::new(), HashSet::new()));
            }
        }
        let Some((d2d, lw, lh_i, icons, pending)) = opt.as_mut() else {
            return;
        };
        if *lw != pw || *lh_i != ph {
            SetWindowPos(hwnd, std::ptr::null_mut(), px, py, pw, ph, SWP_NOACTIVATE);
            d2d.resize(pw as u32, ph as u32);
            *lw = pw;
            *lh_i = ph;
        }

        // Queue crisp 48x48 native OS icons asynchronously (never blocks popup UI on Shell COM).
        for (bid, _, _, exe_path) in &browsers {
            ensure_icon(hwnd, icons, pending, &format!("br:{bid}"), exe_path, &SmartKind::App);
        }
        if !show_browsers {
            for it in items.iter().take(MAX_ROWS) {
                match it.kind {
                    SmartKind::Folder => {
                        ensure_icon(hwnd, icons, pending, "folder:default", &it.target, &it.kind)
                    }
                    SmartKind::App | SmartKind::File => ensure_icon(
                        hwnd,
                        icons,
                        pending,
                        &format!("it:{}", it.target),
                        &it.target,
                        &it.kind,
                    ),
                    _ => {}
                }
            }
        }

        let t = if is_light { Theme::light() } else { Theme::dark() };
        let blue = if is_light { Rgba::rgb(2, 132, 199) } else { Rgba::rgb(56, 189, 248) };
        d2d.set_scale(scale);
        d2d.begin(t.main_bg);
        d2d.draw_metal_shell(0.0, 0.0, POP_W, lh, &t);

        // 1. Left browser icon toggle button (glows sky-blue when Browser Search mode is armed)
        if browser_mode {
            d2d.fill_rounded(ICON_BTN_X, 5.0, ICON_BTN_W, INPUT_H - 10.0, 5.0, blue.with_alpha(0.24));
            d2d.stroke_rounded(
                ICON_BTN_X,
                5.0,
                ICON_BTN_W,
                INPUT_H - 10.0,
                5.0,
                blue.with_alpha(0.85),
                1.1,
            );
        }
        if let Some(Some(bmp)) = icons.get(&format!("br:{active_browser}")) {
            d2d.draw_bitmap(bmp, ICON_BTN_X + 3.0, 8.0, 18.0, 18.0);
        } else {
            let bshort = smart_search::browser_short(&active_browser);
            let bcol = if browser_mode { blue } else { t.text_muted };
            d2d.draw_text(
                bshort,
                ICON_BTN_X,
                5.0,
                ICON_BTN_W,
                INPUT_H - 10.0,
                10.5,
                bcol,
                true,
                TextAlign::Center,
                true,
            );
        }

        // 2. Small dropdown chevron right beside the browser icon
        let chev_col = if show_browsers { blue } else { t.text_dim };
        let ax_c = ARROW_BTN_X + ARROW_BTN_W * 0.5;
        let ay_c = INPUT_H * 0.5;
        d2d.stroke_polyline(
            &[(ax_c - 3.0, ay_c - 1.5), (ax_c, ay_c + 1.8), (ax_c + 3.0, ay_c - 1.5)],
            chev_col,
            1.3,
        );
        d2d.draw_line(CONTROLS_END_X, 9.0, CONTROLS_END_X, INPUT_H - 9.0, t.divider, 1.0);

        // 3. Compact text input + visible active caret
        let tx = CONTROLS_END_X + 6.0;
        let tw_max = POP_W - tx - 26.0;
        let placeholder = if browser_mode && !active_browser.is_empty() {
            format!("Search {}", smart_search::browser_label(&active_browser))
        } else {
            "Apps, files, math…".to_string()
        };
        let show = if query.is_empty() { placeholder.as_str() } else { &query };
        let col = if query.is_empty() { t.text_dim } else { t.text_bright };
        let text_x = if query.is_empty() { tx + 3.0 } else { tx };
        d2d.draw_text(show, text_x, 0.0, tw_max, INPUT_H, 11.4, col, false, TextAlign::Left, true);
        let caret_x = if query.is_empty() {
            tx
        } else {
            (tx + d2d.measure_text_w(&query, 11.4, false) + 1.0).min(tx + tw_max)
        };
        d2d.draw_line(caret_x, 9.5, caret_x, INPUT_H - 9.5, blue.with_alpha(0.85), 1.25);

        // 4. Right submit magnifying glass icon
        let icx = POP_W - 14.0;
        let icy = INPUT_H * 0.5;
        d2d.stroke_circle(icx - 1.2, icy - 1.2, 4.0, blue, 1.5);
        d2d.draw_line(icx + 1.8, icy + 1.8, icx + 4.8, icy + 4.8, blue, 1.6);

        if show_browsers {
            d2d.draw_line(10.0, INPUT_H + 0.5, POP_W - 10.0, INPUT_H + 0.5, t.divider, 1.0);
            for (i, (bid, blbl, bsh, _)) in browsers.iter().take(MAX_ROWS).enumerate() {
                let ry = INPUT_H + 3.0 + i as f32 * ROW_H;
                let is_cur = bid == &active_browser;
                if hover == Some(i) || is_cur {
                    d2d.fill_rounded(
                        6.0,
                        ry,
                        POP_W - 12.0,
                        ROW_H - 2.0,
                        2.0,
                        if is_cur { t.ctrl_active } else { t.row_hover },
                    );
                }
                if let Some(Some(bmp)) = icons.get(&format!("br:{bid}")) {
                    d2d.draw_bitmap(bmp, 11.0, ry + 8.0, 20.0, 20.0);
                } else {
                    d2d.draw_text(
                        bsh,
                        10.0,
                        ry,
                        22.0,
                        ROW_H - 2.0,
                        10.5,
                        if is_cur { blue } else { t.text_muted },
                        true,
                        TextAlign::Center,
                        true,
                    );
                }
                d2d.draw_text(
                    blbl,
                    39.0,
                    ry,
                    POP_W - 60.0,
                    ROW_H - 2.0,
                    11.5,
                    if is_cur { blue } else { t.text_bright },
                    is_cur,
                    TextAlign::Left,
                    true,
                );
                if is_cur {
                    d2d.draw_text("✓", POP_W - 24.0, ry, 16.0, ROW_H - 2.0, 10.8, blue, true, TextAlign::Center, true);
                }
            }
        } else if !items.is_empty() {
            d2d.draw_line(10.0, INPUT_H + 0.5, POP_W - 10.0, INPUT_H + 0.5, t.divider, 1.0);
            for (i, it) in items.iter().take(MAX_ROWS).enumerate() {
                let ry = INPUT_H + 3.0 + i as f32 * ROW_H;
                if hover == Some(i) || sel == i {
                    d2d.fill_rounded(6.0, ry, POP_W - 12.0, ROW_H - 2.0, 2.0, t.row_hover);
                }
                let icon_opt = match it.kind {
                    SmartKind::Folder => icons.get("folder:default").and_then(|o| o.as_ref()),
                    SmartKind::App | SmartKind::File => {
                        icons.get(&format!("it:{}", it.target)).and_then(|o| o.as_ref())
                    }
                    _ => None,
                };
                if let Some(bmp) = icon_opt {
                    d2d.draw_bitmap(bmp, 11.0, ry + 7.0, 22.0, 22.0);
                } else if it.kind == SmartKind::Math {
                    d2d.draw_text("=", 10.0, ry, 24.0, ROW_H - 2.0, 15.0, blue, true, TextAlign::Center, true);
                } else if it.kind == SmartKind::Web {
                    d2d.stroke_circle(20.5, ry + 16.5, 4.6, blue, 1.45);
                    d2d.draw_line(23.8, ry + 19.8, 27.0, ry + 23.0, blue, 1.5);
                } else {
                    d2d.stroke_rounded(14.0, ry + 9.0, 16.0, 18.0, 2.0, t.text_dim, 1.3);
                }
                d2d.draw_text(&it.name, 41.0, ry + 3.0, POP_W - 50.0, 17.0, 11.4, t.text_bright, true, TextAlign::Left, true);
                d2d.draw_text(&it.subtitle, 41.0, ry + 19.0, POP_W - 50.0, 14.0, 9.4, t.text_dim, false, TextAlign::Left, true);
            }
        }
        let _ = d2d.end();
    });
}
