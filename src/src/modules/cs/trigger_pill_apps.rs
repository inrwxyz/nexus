//! Secondary 54px "Apps" Slim Rail flyout docked beside the Edge Toolbar with a crisp 10px gap.
//! Uses premultiplied DirectComposition so all 4 corners render silky 10px anodized metal curves.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowRect, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SetCursor, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    IDC_HAND, MSG, SWP_NOACTIVATE, SW_SHOWNOACTIVATE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::modules::app_icons;
use crate::settings::PinnedApp;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::theme::{Rgba, Theme};

const RAIL_W: f32 = 54.0;
const RAIL_GAP: f32 = 8.0;
const TIMER_DISMISS: usize = 1;
const WM_APP_REFRESH: u32 = WM_APP + 10;
const WM_APP_ICON_READY: u32 = WM_APP + 12;
const WM_MOUSELEAVE: u32 = 0x02A3;

type ReadyIcon = (String, Option<(u32, u32, Vec<u8>)>);

fn ready_icons() -> &'static Mutex<Vec<ReadyIcon>> {
    static Q: OnceLock<Mutex<Vec<ReadyIcon>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

#[derive(Clone)]
struct AppsFlyoutCfg {
    edge: String,
    bar_rect: (i32, i32, i32, i32),    // (x, y, w, h) of full Edge Toolbar window
    anchor_rect: (i32, i32, i32, i32), // (x, y, w, h) of Apps button in screen px
    scale: f32,
    is_light: bool,
    items: Vec<PinnedApp>,
    max_visible: usize,
    on_add_app: Arc<dyn Fn() + Send + Sync>,
    on_closed: Arc<dyn Fn() + Send + Sync>,
}

struct FlyoutState {
    hwnd: isize,
    cfg: Option<AppsFlyoutCfg>,
    hover_idx: Option<isize>, // 0..N = item, -1 = "+" add button
    down_idx: Option<isize>,
    tracking_leave: bool,
    opened_at: Option<Instant>,
    scroll_idx: usize,
}

struct FlyoutGfx {
    d2d: D2d,
    icons: HashMap<String, Option<ID2D1Bitmap>>,
    pending: HashSet<String>,
    fallback_app: Option<ID2D1Bitmap>,
    fallback_folder: Option<ID2D1Bitmap>,
    last_w: i32,
    last_h: i32,
}

thread_local! {
    static GFX: std::cell::RefCell<Option<FlyoutGfx>> = const { std::cell::RefCell::new(None) };
}

fn state() -> &'static Mutex<FlyoutState> {
    static ST: OnceLock<Mutex<FlyoutState>> = OnceLock::new();
    ST.get_or_init(|| {
        Mutex::new(FlyoutState {
            hwnd: 0,
            cfg: None,
            hover_idx: None,
            down_idx: None,
            tracking_leave: false,
            opened_at: None,
            scroll_idx: 0,
        })
    })
}

pub fn is_open() -> bool {
    state().lock().unwrap_or_else(|e| e.into_inner()).hwnd != 0
}

pub fn close_if_open() {
    let hwnd = state().lock().unwrap_or_else(|e| e.into_inner()).hwnd;
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
        }
    }
}

pub fn sync_if_open(is_light: bool, items: Vec<PinnedApp>, max_visible: u8) {
    let hwnd = {
        let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cfg) = st.cfg.as_mut() {
            cfg.is_light = is_light;
            cfg.items = items;
            cfg.max_visible = max_visible.clamp(4, 12) as usize;
        }
        st.hwnd
    };
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(hwnd as HWND, WM_APP_REFRESH, 0, 0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn toggle(
    edge: &str,
    bar_rect: (i32, i32, i32, i32),
    anchor_x: i32,
    anchor_y: i32,
    anchor_w: i32,
    anchor_h: i32,
    scale: f32,
    is_light: bool,
    items: Vec<PinnedApp>,
    max_visible: u8,
    on_add_app: Arc<dyn Fn() + Send + Sync>,
    on_closed: Arc<dyn Fn() + Send + Sync>,
) {
    if is_open() {
        close_if_open();
        return;
    }
    let cfg = AppsFlyoutCfg {
        edge: edge.to_string(),
        bar_rect,
        anchor_rect: (anchor_x, anchor_y, anchor_w, anchor_h),
        scale: if scale.is_finite() && scale > 0.5 { scale } else { 1.0 },
        is_light,
        items,
        max_visible: max_visible.clamp(4, 12) as usize,
        on_add_app,
        on_closed,
    };
    {
        let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
        st.cfg = Some(cfg);
        st.hover_idx = None;
        st.down_idx = None;
        st.opened_at = Some(Instant::now());
        st.scroll_idx = 0;
    }
    spawn_thread();
}

type RailHit = (f32, f32, f32, f32, isize);

fn rail_layout(total_count: usize, max_visible: usize, scroll_idx: usize, is_top: bool) -> (f32, f32, Vec<RailHit>, usize) {
    let vis = total_count.min(max_visible.clamp(4, 12));
    let max_scroll = total_count.saturating_sub(vis);
    let start = scroll_idx.min(max_scroll);
    let mut hits = Vec::with_capacity(vis + 1);
    if is_top {
        let mut cx = 10.0;
        let h = RAIL_W;
        for i in 0..vis {
            hits.push((cx, 9.0, 36.0, 36.0, (start + i) as isize));
            cx += 38.0;
        }
        if vis > 0 {
            cx += 8.0;
        }
        hits.push((cx, 11.0, 32.0, 32.0, -1));
        cx += 40.0;
        (cx, h, hits, start)
    } else {
        let mut cy = 28.0; // space for compact "Apps" header + hairline divider
        for i in 0..vis {
            hits.push((8.0, cy, 38.0, 34.0, (start + i) as isize));
            cy += 36.0;
        }
        cy += 9.0; // hairline divider
        hits.push((9.0, cy, 36.0, 28.0, -1));
        cy += 36.0;
        (RAIL_W, cy, hits, start)
    }
}

fn compute_flyout_pos(cfg: &AppsFlyoutCfg, ww: i32, wh: i32) -> (i32, i32) {
    let (bx, by, bw, bh) = cfg.bar_rect;
    let (ax, ay, aw, ah) = cfg.anchor_rect;
    let gap = (RAIL_GAP * cfg.scale).round().clamp(6.0, 9.0) as i32;
    let work = unsafe {
        let hmon = MonitorFromPoint(POINT { x: bx + bw / 2, y: by + bh / 2 }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT { left: 0, top: 0, right: 1920, bottom: 1032 }
        }
    };
    // Short lists (<=4) open beside the Apps button; larger lists center middle-to-middle on the toolbar.
    let center_on_bar = cfg.items.len() >= 5;
    let (x, y) = match cfg.edge.as_str() {
        "left" => {
            let cy = if center_on_bar { by + bh / 2 } else { ay + ah / 2 };
            let raw_y = if center_on_bar {
                cy - wh / 2
            } else {
                (cy - wh / 2).clamp(by + 6, (by + bh - wh - 6).max(by + 6))
            };
            (bx + bw + gap, raw_y)
        }
        "top" => {
            let cx = if center_on_bar { bx + bw / 2 } else { ax + aw / 2 };
            let raw_x = if center_on_bar {
                cx - ww / 2
            } else {
                (cx - ww / 2).clamp(bx + 6, (bx + bw - ww - 6).max(bx + 6))
            };
            (raw_x, by + bh + gap)
        }
        _ => {
            let cy = if center_on_bar { by + bh / 2 } else { ay + ah / 2 };
            let raw_y = if center_on_bar {
                cy - wh / 2
            } else {
                (cy - wh / 2).clamp(by + 6, (by + bh - wh - 6).max(by + 6))
            };
            (bx - gap - ww, raw_y)
        }
    };
    (
        x.clamp(work.left + 4, (work.right - ww - 4).max(work.left + 4)),
        y.clamp(work.top + 4, (work.bottom - wh - 4).max(work.top + 4)),
    )
}

unsafe fn render_flyout(hwnd: HWND, reposition: bool) {
    let (cfg, hover_idx, scroll_idx) = {
        let st = state().lock().unwrap_or_else(|e| e.into_inner());
        let Some(c) = st.cfg.clone() else { return };
        (c, st.hover_idx, st.scroll_idx)
    };
    let is_top = cfg.edge == "top";
    let (lw, lh, hits, clamped_scroll) = rail_layout(cfg.items.len(), cfg.max_visible, scroll_idx, is_top);
    if clamped_scroll != scroll_idx {
        state().lock().unwrap_or_else(|e| e.into_inner()).scroll_idx = clamped_scroll;
    }
    let ww = (lw * cfg.scale).round().max(1.0) as i32;
    let wh = (lh * cfg.scale).round().max(1.0) as i32;
    let (wx, wy) = compute_flyout_pos(&cfg, ww, wh);

    GFX.with(|cell| {
        let mut opt = cell.borrow_mut();
        if opt.is_none() {
            if let Ok(d2d) = D2d::new_alpha(hwnd as isize, ww as u32, wh as u32) {
                let dark: i32 = if cfg.is_light { 0 } else { 1 };
                let no_round: i32 = 1;
                let border_none: u32 = 0xFFFF_FFFE;
                let _ = DwmSetWindowAttribute(hwnd as _, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const i32 as *const _, 4);
                let _ = DwmSetWindowAttribute(hwnd as _, 33, &no_round as *const i32 as *const _, 4);
                let _ = DwmSetWindowAttribute(hwnd as _, 34, &border_none as *const u32 as *const _, 4);
                let fallback_app = app_icons::decode_embedded_icon(&d2d, "apps", 32);
                let fallback_folder = app_icons::decode_embedded_icon(&d2d, "folder", 32);
                *opt = Some(FlyoutGfx {
                    d2d,
                    icons: HashMap::new(),
                    pending: HashSet::new(),
                    fallback_app,
                    fallback_folder,
                    last_w: ww,
                    last_h: wh,
                });
            }
        }
        let Some(gfx) = opt.as_mut() else { return };

        if gfx.last_w != ww || gfx.last_h != wh || reposition {
            SetWindowPos(hwnd, std::ptr::null_mut(), wx, wy, ww, wh, SWP_NOACTIVATE);
            if gfx.last_w != ww || gfx.last_h != wh {
                gfx.d2d.resize(ww as u32, wh as u32);
                gfx.last_w = ww;
                gfx.last_h = wh;
            }
        }

        // Queue missing Windows Shell icons asynchronously so this flyout never blocks on COM.
        for item in &cfg.items {
            if !gfx.icons.contains_key(&item.path) && gfx.pending.insert(item.path.clone()) {
                let p = item.path.clone();
                let key = item.path.clone();
                let hwnd_i = hwnd as isize;
                app_icons::request_shell_icon_async(p, None, move |res| {
                    {
                        let mut q = ready_icons().lock().unwrap_or_else(|e| e.into_inner());
                        if q.len() >= 128 {
                            q.remove(0);
                        }
                        q.push((key, res));
                    }
                    let _ = PostMessageW(hwnd_i as HWND, WM_APP_ICON_READY, 0, 0);
                });
            }
        }

        let t = if cfg.is_light { Theme::light() } else { Theme::dark() };
        gfx.d2d.set_scale(cfg.scale);
        gfx.d2d.begin_transparent();
        gfx.d2d.draw_metal_shell_rounded(0.0, 0.0, lw, lh, (16.0, 16.0, 16.0, 16.0), &t, t.outer_border, None);

        if !is_top {
            gfx.d2d.draw_text("Apps", 4.0, 6.0, lw - 8.0, 16.0, 9.8, t.text_dim, true, TextAlign::Center, true);
            gfx.d2d.draw_line(10.0, 23.5, lw - 10.0, 23.5, t.divider, 1.0);
        }

        for (hx, hy, hw, hh, idx) in &hits {
            if hover_idx == Some(*idx) {
                gfx.d2d.fill_rounded(*hx, *hy, *hw, *hh, 5.0, t.ctrl_hover);
            }
            let cx = hx + hw * 0.5;
            let cy = hy + hh * 0.5;
            if *idx == -1 {
                let sep_pos = if is_top { *hx - 4.5 } else { *hy - 4.5 };
                if is_top {
                    gfx.d2d.draw_line(sep_pos, 11.0, sep_pos, lh - 11.0, t.divider, 1.0);
                } else {
                    gfx.d2d.draw_line(10.0, sep_pos, lw - 10.0, sep_pos, t.divider, 1.0);
                }
                let col = if hover_idx == Some(-1) { t.text_bright } else { t.text_muted };
                gfx.d2d.draw_line(cx - 5.0, cy, cx + 5.0, cy, col, 1.6);
                gfx.d2d.draw_line(cx, cy - 5.0, cx, cy + 5.0, col, 1.6);
            } else if let Some(item) = cfg.items.get(*idx as usize) {
                let bmp = gfx
                    .icons
                    .get(&item.path)
                    .and_then(|o| o.as_ref())
                    .or(if item.is_folder {
                        gfx.fallback_folder.as_ref()
                    } else {
                        gfx.fallback_app.as_ref()
                    });
                if let Some(b) = bmp {
                    gfx.d2d.draw_bitmap(b, (cx - 10.0).round(), (cy - 10.0).round(), 20.0, 20.0);
                } else {
                    let ch = item.label.chars().next().unwrap_or('?').to_ascii_uppercase().to_string();
                    gfx.d2d.fill_rounded(cx - 10.0, cy - 10.0, 20.0, 20.0, 4.0, Rgba::rgb(56, 189, 248));
                    gfx.d2d.draw_text(&ch, cx - 10.0, cy - 10.0, 20.0, 20.0, 10.0, Rgba::rgb(15, 23, 42), true, TextAlign::Center, true);
                }
            }
        }

        let _ = gfx.d2d.end();
    });
}

fn hit_test(lx: f32, ly: f32) -> Option<isize> {
    let st = state().lock().unwrap_or_else(|e| e.into_inner());
    let cfg = st.cfg.as_ref()?;
    let (_, _, hits, _) = rail_layout(cfg.items.len(), cfg.max_visible, st.scroll_idx, cfg.edge == "top");
    let sx = lx / cfg.scale;
    let sy = ly / cfg.scale;
    hits.into_iter()
        .find(|(x, y, w, h, _)| sx >= *x && sx <= x + w && sy >= *y && sy <= y + h)
        .map(|(_, _, _, _, idx)| idx)
}

fn spawn_thread() {
    thread::spawn(|| unsafe {
        let com_ok = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
        .is_ok();
        let class_name: Vec<u16> = "InexLinkAppsSlimRailV1\0".encode_utf16().collect();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_HAND),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            54,
            120,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        state().lock().unwrap_or_else(|e| e.into_inner()).hwnd = hwnd as isize;
        render_flyout(hwnd, true);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, TIMER_DISMISS, 30, None);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        KillTimer(hwnd, TIMER_DISMISS);
        GFX.with(|c| {
            *c.borrow_mut() = None;
        });
        if com_ok {
            windows::Win32::System::Com::CoUninitialize();
        }
        let on_closed = {
            let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
            st.hwnd = 0;
            st.hover_idx = None;
            st.down_idx = None;
            st.tracking_leave = false;
            st.opened_at = None;
            st.cfg.as_ref().map(|c| c.on_closed.clone())
        };
        if let Some(cb) = on_closed {
            cb();
        }
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_REFRESH => {
            render_flyout(hwnd, true);
            0
        }
        WM_APP_ICON_READY => {
            let drained: Vec<ReadyIcon> = ready_icons()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .drain(..)
                .collect();
            let mut changed = false;
            GFX.with(|cell| {
                if let Some(gfx) = cell.borrow_mut().as_mut() {
                    for (path, opt_px) in drained {
                        gfx.pending.remove(&path);
                        let bmp = opt_px.and_then(|(w, h, px)| gfx.d2d.create_pbgra_bitmap(w, h, &px));
                        gfx.icons.insert(path, bmp);
                        changed = true;
                    }
                }
            });
            if changed {
                render_flyout(hwnd, false);
            }
            0
        }
        WM_MOUSEMOVE => {
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let hit = hit_test(lx, ly);
            let changed = {
                let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
                let ch = st.hover_idx != hit;
                st.hover_idx = hit;
                if !st.tracking_leave {
                    st.tracking_leave = true;
                    let mut tme = windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>() as u32,
                        dwFlags: windows_sys::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = windows_sys::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&mut tme);
                }
                ch
            };
            if changed {
                render_flyout(hwnd, false);
            }
            0
        }
        WM_MOUSELEAVE => {
            let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
            st.tracking_leave = false;
            st.hover_idx = None;
            drop(st);
            render_flyout(hwnd, false);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16;
            let changed = {
                let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
                let max_s = st
                    .cfg
                    .as_ref()
                    .map(|c| c.items.len().saturating_sub(c.max_visible.clamp(4, 12)))
                    .unwrap_or(0);
                if max_s == 0 {
                    false
                } else {
                    let next = if delta < 0 {
                        (st.scroll_idx + 1).min(max_s)
                    } else {
                        st.scroll_idx.saturating_sub(1)
                    };
                    let ch = next != st.scroll_idx;
                    st.scroll_idx = next;
                    ch
                }
            };
            if changed {
                render_flyout(hwnd, false);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            state().lock().unwrap_or_else(|e| e.into_inner()).down_idx = hit_test(lx, ly);
            0
        }
        WM_LBUTTONUP => {
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let hit = hit_test(lx, ly);
            let (down, launch_target, on_add) = {
                let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
                let d = st.down_idx.take();
                let target = if d == hit {
                    match hit {
                        Some(idx) if idx >= 0 => st.cfg.as_ref().and_then(|c| c.items.get(idx as usize)).cloned(),
                        _ => None,
                    }
                } else {
                    None
                };
                let add_cb = if d == Some(-1) && hit == Some(-1) {
                    st.cfg.as_ref().map(|c| c.on_add_app.clone())
                } else {
                    None
                };
                (d, target, add_cb)
            };
            if let Some(cb) = on_add {
                DestroyWindow(hwnd);
                thread::spawn(move || cb());
            } else if let Some(item) = launch_target {
                DestroyWindow(hwnd);
                thread::spawn(move || app_icons::launch_pinned_item(&item.path, item.is_folder));
            } else if down.is_none() {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_DISMISS {
                let (opened_at, anchor_rect) = {
                    let st = state().lock().unwrap_or_else(|e| e.into_inner());
                    (st.opened_at, st.cfg.as_ref().map(|c| c.anchor_rect))
                };
                let past_grace = opened_at
                    .map(|t0| t0.elapsed().as_millis() >= 180)
                    .unwrap_or(true);
                if !past_grace {
                    return 0;
                }
                if GetAsyncKeyState(VK_ESCAPE as i32) < 0 {
                    DestroyWindow(hwnd);
                    return 0;
                }
                let btn_down = (GetAsyncKeyState(VK_LBUTTON as i32) < 0)
                    || (GetAsyncKeyState(VK_RBUTTON as i32) < 0)
                    || (GetAsyncKeyState(VK_MBUTTON as i32) < 0);
                if btn_down {
                    let mut pt = POINT { x: 0, y: 0 };
                    let mut rc: RECT = std::mem::zeroed();
                    if GetCursorPos(&mut pt) != 0 && GetWindowRect(hwnd, &mut rc) != 0 {
                        let in_flyout = pt.x >= rc.left && pt.x <= rc.right && pt.y >= rc.top && pt.y <= rc.bottom;
                        let in_anchor = anchor_rect
                            .map(|(ax, ay, aw, ah)| pt.x >= ax && pt.x <= ax + aw && pt.y >= ay && pt.y <= ay + ah)
                            .unwrap_or(false);
                        if !in_flyout && !in_anchor {
                            DestroyWindow(hwnd);
                        }
                    }
                }
            }
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) == 0 {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
