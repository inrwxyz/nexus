//! Visual screenshot verification harness for the Smart Search popup flyout.

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, GetWindowRect, PeekMessageW, ShowWindow, TranslateMessage,
    MSG, PM_REMOVE, SW_SHOW,
};

use super::render::redraw;
use super::{create_popup_hwnd, drain_ready_icons, load_browsers, pstate, INPUT_H, MAX_ROWS, POP_GFX, POP_W};
use crate::modules::smart_search;

unsafe fn capture_hwnd_png(hwnd: HWND, path: &std::path::Path) -> bool {
    let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if GetWindowRect(hwnd, &mut wr) == 0 {
        return false;
    }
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
    let lines = GetDIBits(
        mem,
        bmp,
        0,
        h as u32,
        pixels.as_mut_ptr() as *mut _,
        &mut bi,
        DIB_RGB_COLORS,
    );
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
        std::fs::write(path, png).is_ok()
    } else {
        false
    }
}

/// Visual golden harness: renders & captures all 3 Smart Search popup states (idle, browsers, results).
pub fn render_verify_shots(out_dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let blist = load_browsers();
    let active = blist.first().map(|x| x.0.clone()).unwrap_or_default();
    let sample_items = smart_search::search_sync("projects", MAX_ROWS);
    {
        let mut s = pstate().lock().unwrap();
        s.edge = "right".to_string();
        s.anchor_x = 1200;
        s.anchor_y = 400;
        s.anchor_w = 54;
        s.anchor_h = 32;
        s.scale = 1.0;
        s.is_light = false;
        s.active_browser = active;
        s.browser_mode = false;
        s.show_browsers = false;
        s.browsers = blist;
        s.query.clear();
        s.items.clear();
        s.sel = 0;
        s.hover = Some(1);
        s.verify_mode = true;
    }
    unsafe {
        let hwnd = create_popup_hwnd("NexusSmartSearchVerify", 600, 320, POP_W as i32, INPUT_H as i32);
        if hwnd.is_null() {
            return;
        }
        ShowWindow(hwnd, SW_SHOW);
        let pump = || {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        };

        let wait_icons = || {
            let t0 = std::time::Instant::now();
            loop {
                pump();
                let _ = drain_ready_icons();
                let pending_empty = POP_GFX.with(|c| {
                    c.borrow().as_ref().map(|(_, _, _, _, p)| p.is_empty()).unwrap_or(true)
                });
                if pending_empty || t0.elapsed() >= std::time::Duration::from_millis(1200) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        };

        // 1. Default Smart Search bar
        redraw(hwnd);
        wait_icons();
        std::thread::sleep(std::time::Duration::from_millis(60));
        redraw(hwnd);
        let _ = capture_hwnd_png(hwnd, &out_dir.join("10_popup_smart.png"));

        // 2. Installed-browsers dropdown
        {
            let mut s = pstate().lock().unwrap();
            s.show_browsers = true;
            s.hover = Some(0);
        }
        redraw(hwnd);
        wait_icons();
        std::thread::sleep(std::time::Duration::from_millis(60));
        redraw(hwnd);
        let _ = capture_hwnd_png(hwnd, &out_dir.join("11_popup_browsers.png"));

        // 3. Local Smart Search results for "projects"
        {
            let mut s = pstate().lock().unwrap();
            s.show_browsers = false;
            s.query = "projects".to_string();
            s.items = sample_items;
            s.hover = Some(0);
        }
        redraw(hwnd);
        wait_icons();
        std::thread::sleep(std::time::Duration::from_millis(60));
        redraw(hwnd);
        let _ = capture_hwnd_png(hwnd, &out_dir.join("12_popup_results.png"));

        DestroyWindow(hwnd);
        POP_GFX.with(|c| {
            *c.borrow_mut() = None;
        });
        pstate().lock().unwrap().verify_mode = false;
    }
}
