// cs/trigger_pill.rs — Readable frosted acrylic edge-docking toolbar.
// Expanded bar: 54px wide (Left/Right) or 50px tall (Top) with crisp 40px RAM ring,
// 2-line readable network speed (value + ↑/↓ KB/s or MB/s), spacious icons, and real favicons
// drawn cleanly without white square boxes.
// Collapsed auto-hide pill: stays tiny (9px × 48px vertical, 48px × 9px horizontal) — never grows.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    GetDC, GetDeviceCaps, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, LOGPIXELSX, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetWindowRect,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW, TrackPopupMenu,
    TranslateMessage, ASFW_ANY, CS_HREDRAW, CS_VREDRAW, IDC_HAND, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, MSG, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SW_HIDE, SW_SHOWNOACTIVATE, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::modules::home_tools::{self, NetSpeedTracker};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::theme::{Rgba, Theme};

const WM_APP_VISIBILITY: u32 = WM_APP + 2;
const WM_APP_REFRESH: u32 = WM_APP + 3;
const TIMER_NET: usize = 1;
const TIMER_HOVER: usize = 2;
const TIMER_SPIN: usize = 3;
const TIMER_SLIDE: usize = 4;

const MENU_TOP: usize = 2001;
const MENU_LEFT: usize = 2002;
const MENU_RIGHT: usize = 2003;
const MENU_AUTOHIDE: usize = 2004;
const MENU_OPEN_NEXUS: usize = 2005;
const MENU_HIDE: usize = 2006;

// Expanded toolbar dimensions: clearly readable at 1080p desktop scale
const BAR_W: f32 = 54.0;
const BAR_H_TOP: f32 = 50.0;
// Collapsed auto-hide pill stays compact and fixed — never grows with toolbar size
const PILL_THICKNESS: f32 = 9.0;
const PILL_LENGTH: f32 = 48.0;
const BOOST_ANIM_SECS: f32 = 1.25;

#[derive(Debug, Clone)]
pub struct ToolbarConfig {
    pub enabled: bool,
    pub edge: String, // "right" | "left" | "top"
    pub offset: f32,  // 0.08..=0.92
    pub auto_hide: bool,
    pub is_light: bool,
    pub quick_links_enabled: bool,
    pub shortcuts: Vec<String>,
    pub browser: String,
    pub quick_links: Vec<(String, String)>,
}

impl Default for ToolbarConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            edge: "right".to_string(),
            offset: 0.5,
            auto_hide: false,
            is_light: false,
            quick_links_enabled: false,
            shortcuts: vec![
                "cts".to_string(),
                "bing".to_string(),
                "calc".to_string(),
                "shots".to_string(),
                "notepad".to_string(),
            ],
            browser: String::new(),
            quick_links: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct ToolbarCallbacks {
    pub on_circle_search: Arc<dyn Fn() + Send + Sync>,
    pub on_open_nexus: Arc<dyn Fn() + Send + Sync>,
    pub on_layout_changed: Arc<dyn Fn(String, f32, bool) + Send + Sync>,
    pub on_hide_toolbar: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ToolbarHit {
    Orb,
    MusicSearch,
    Shortcut(String),
    QuickLink(usize),
    SmartSearch,
    Menu,
}

#[derive(Debug, Clone)]
struct HitZone {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    kind: ToolbarHit,
}

struct PillRuntime {
    cfg: ToolbarConfig,
    cbs: Option<ToolbarCallbacks>,
    temp_hidden: bool,
    hwnd: isize,
    scale: f32,
    expanded: bool,
    showing_pill: bool, // true when collapsed to tiny 9x48 / 48x9 pill window
    slide_t: f32,       // 0.0 = tucked at edge, 1.0 = fully slid out
    slide_target: f32,
    hover_hit: Option<ToolbarHit>,
    ram_pct: u32,
    boost_from_ram: u32,
    boost_to_ram: u32,
    boost_start: Option<Instant>,
    up_bps: f64,
    dn_bps: f64,
    spinning: bool,
    hits: Vec<HitZone>,
    mouse_down: bool,
    dragging: bool,
    down_screen: (i32, i32),
    win_start: (i32, i32),
    down_hit: Option<ToolbarHit>,
    leave_ticks: u8,
}

struct ToolbarGfx {
    d2d: D2d,
    favicons: HashMap<String, ID2D1Bitmap>,
    last_w: i32,
    last_h: i32,
    last_light: bool,
    last_pill: bool,
}

thread_local! {
    static GFX: std::cell::RefCell<Option<ToolbarGfx>> = const { std::cell::RefCell::new(None) };
}

fn runtime() -> &'static Mutex<PillRuntime> {
    static RT: OnceLock<Mutex<PillRuntime>> = OnceLock::new();
    RT.get_or_init(|| {
        Mutex::new(PillRuntime {
            cfg: ToolbarConfig::default(),
            cbs: None,
            temp_hidden: false,
            hwnd: 0,
            scale: 1.0,
            expanded: true,
            showing_pill: false,
            slide_t: 1.0,
            slide_target: 1.0,
            hover_hit: None,
            ram_pct: 0,
            boost_from_ram: 0,
            boost_to_ram: 0,
            boost_start: None,
            up_bps: 0.0,
            dn_bps: 0.0,
            spinning: false,
            hits: Vec::new(),
            mouse_down: false,
            dragging: false,
            down_screen: (0, 0),
            win_start: (0, 0),
            down_hit: None,
            leave_ticks: 0,
        })
    })
}

fn net_tracker() -> &'static Mutex<NetSpeedTracker> {
    static NT: OnceLock<Mutex<NetSpeedTracker>> = OnceLock::new();
    NT.get_or_init(|| Mutex::new(NetSpeedTracker::new()))
}

pub fn set_enabled(enabled: bool, on_trigger: Arc<dyn Fn() + Send + Sync>) {
    let mut cfg = runtime().lock().unwrap().cfg.clone();
    cfg.enabled = enabled;
    let cbs = ToolbarCallbacks {
        on_circle_search: on_trigger,
        on_open_nexus: Arc::new(crate::ui::request_show_window),
        on_layout_changed: Arc::new(|_, _, _| {}),
        on_hide_toolbar: Arc::new(|| {}),
    };
    sync_toolbar(cfg, cbs);
}

pub fn sync_toolbar(cfg: ToolbarConfig, cbs: ToolbarCallbacks) {
    let (hwnd, running) = {
        let mut rt = runtime().lock().unwrap();
        let was_auto = rt.cfg.auto_hide;
        rt.cfg = cfg.clone();
        rt.cbs = Some(cbs);
        if !cfg.enabled {
            rt.temp_hidden = false;
            rt.hover_hit = None;
            rt.spinning = false;
            rt.boost_start = None;
        } else if !was_auto && cfg.auto_hide {
            rt.expanded = false;
            rt.showing_pill = true;
            rt.slide_target = 0.0;
            rt.slide_t = 0.0;
        } else if !cfg.auto_hide {
            rt.expanded = true;
            rt.showing_pill = false;
            rt.slide_target = 1.0;
            rt.slide_t = 1.0;
        }
        let (r, _, _) = home_tools::read_ram_snapshot();
        rt.ram_pct = r;
        (rt.hwnd, rt.hwnd != 0)
    };

    if cfg.enabled && !running {
        spawn_pill_thread();
    } else if !cfg.enabled && hwnd != 0 {
        unsafe {
            PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
        }
    } else if cfg.enabled && hwnd != 0 {
        unsafe {
            PostMessageW(hwnd as HWND, WM_APP_REFRESH, 0, 0);
        }
    }
}

pub fn set_capture_hidden(hidden: bool) {
    let (hwnd, enabled) = {
        let mut rt = runtime().lock().unwrap();
        rt.temp_hidden = hidden;
        (rt.hwnd, rt.cfg.enabled)
    };
    if hwnd != 0 && enabled {
        unsafe {
            PostMessageW(
                hwnd as HWND,
                WM_APP_VISIBILITY,
                if hidden { 0 } else { 1 },
                0,
            );
        }
    }
}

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

fn current_work_area(pt: POINT) -> RECT {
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

fn active_links(cfg: &ToolbarConfig) -> Vec<(String, String)> {
    if !cfg.quick_links_enabled {
        return Vec::new();
    }
    cfg.quick_links.iter().take(3).cloned().collect()
}

fn ease_out_cubic(t: f32) -> f32 {
    let c = 1.0 - t.clamp(0.0, 1.0);
    1.0 - c * c * c
}

unsafe fn apply_glass_style(hwnd: HWND, is_light: bool, as_pill: bool) {
    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }
    #[repr(C)]
    struct WcaData {
        attrib: u32,
        pv_data: *mut c_void,
        cb_data: usize,
    }
    type SetWcaFn = unsafe extern "system" fn(HWND, *mut WcaData) -> i32;

    let theme = if is_light { Theme::light() } else { Theme::dark() };
    let dark: i32 = if is_light { 0 } else { 1 };
    // Collapsed auto-hide pill is rounded & softer; expanded toolbar is flat flush rectangular.
    let corner_pref: i32 = if as_pill { 2 } else { 1 };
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

    let hmod = LoadLibraryA(c"user32.dll".as_ptr().cast());
    if !hmod.is_null() {
        if let Some(proc_addr) = GetProcAddress(hmod, c"SetWindowCompositionAttribute".as_ptr().cast()) {
            let set_wca: SetWcaFn = std::mem::transmute::<_, SetWcaFn>(proc_addr);
            let mut policy = AccentPolicy {
                accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
                accent_flags: 0,
                gradient_color: theme.swca_gradient_color(),
                animation_id: 0,
            };
            let mut data = WcaData {
                attrib: 19,
                pv_data: &mut policy as *mut _ as *mut c_void,
                cb_data: std::mem::size_of::<AccentPolicy>(),
            };
            let _ = set_wca(hwnd, &mut data);
        }
    }
}

fn compute_layout(cfg: &ToolbarConfig, as_pill: bool) -> (f32, f32, Vec<HitZone>) {
    let is_top = cfg.edge == "top";
    if as_pill {
        return if is_top {
            (PILL_LENGTH, PILL_THICKNESS, Vec::new())
        } else {
            (PILL_THICKNESS, PILL_LENGTH, Vec::new())
        };
    }

    let links = active_links(cfg);
    // Keep Circle to Search & Music Search permanently pinned right at the top of the action icons.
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
        cx += 44.0 + 42.0 + 42.0 + 12.0; // orb + 2 stacked speed columns + divider
        hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::Shortcut("cts".to_string()) });
        cx += 33.0;
        hz.push(HitZone { x: cx, y: 8.0, w: 32.0, h: 34.0, kind: ToolbarHit::MusicSearch });
        cx += 33.0;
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
        cy += 46.0 + 62.0 + 10.0; // orb + 2 clean 2-line speed blocks + divider
        hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::Shortcut("cts".to_string()) });
        cy += 33.0;
        hz.push(HitZone { x: 8.0, y: cy, w: 38.0, h: 32.0, kind: ToolbarHit::MusicSearch });
        cy += 33.0;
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

fn compute_pos(work: RECT, edge: &str, offset: f32, ww: i32, wh: i32, slide_t: f32, as_pill: bool) -> (i32, i32) {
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

unsafe fn position_only(hwnd: HWND) {
    let (cfg, slide_t, as_pill, s) = {
        let rt = runtime().lock().unwrap();
        (rt.cfg.clone(), rt.slide_t, rt.showing_pill, rt.scale)
    };
    let (lw, lh, _) = compute_layout(&cfg, as_pill);
    let ww = (lw * s).round().max(1.0) as i32;
    let wh = (lh * s).round().max(1.0) as i32;
    let mut rc: RECT = std::mem::zeroed();
    let _ = GetWindowRect(hwnd, &mut rc);
    let work = current_work_area(POINT { x: rc.left, y: rc.top });
    let (wx, wy) = compute_pos(work, &cfg.edge, cfg.offset, ww, wh, slide_t, as_pill);
    SetWindowPos(hwnd, std::ptr::null_mut(), wx, wy, 0, 0, SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE);
}

unsafe fn render_toolbar(hwnd: HWND, reposition: bool) {
    let (cfg, as_pill, hover_hit, ram_pct, boost_start, boost_from, boost_to, up_bps, dn_bps, slide_t, s) = {
        let rt = runtime().lock().unwrap();
        (
            rt.cfg.clone(),
            rt.showing_pill,
            rt.hover_hit.clone(),
            rt.ram_pct,
            rt.boost_start,
            rt.boost_from_ram,
            rt.boost_to_ram,
            rt.up_bps,
            rt.dn_bps,
            rt.slide_t,
            rt.scale,
        )
    };
    let (lw, lh, hits) = compute_layout(&cfg, as_pill);
    let ww = (lw * s).round().max(1.0) as i32;
    let wh = (lh * s).round().max(1.0) as i32;

    {
        let mut rt = runtime().lock().unwrap();
        rt.hits = hits
            .iter()
            .map(|h| HitZone { x: h.x * s, y: h.y * s, w: h.w * s, h: h.h * s, kind: h.kind.clone() })
            .collect();
    }

    let mut cur_rc: RECT = std::mem::zeroed();
    let got_rc = GetWindowRect(hwnd, &mut cur_rc) != 0;
    let (wx, wy) = if reposition || !got_rc {
        let work = current_work_area(POINT { x: cur_rc.left, y: cur_rc.top });
        compute_pos(work, &cfg.edge, cfg.offset, ww, wh, slide_t, as_pill)
    } else {
        (cur_rc.left, cur_rc.top)
    };

    GFX.with(|cell| {
        let mut opt = cell.borrow_mut();
        if opt.is_none() {
            if let Ok(d2d) = D2d::new(hwnd as isize, ww as u32, wh as u32) {
                apply_glass_style(hwnd, cfg.is_light, as_pill);
                *opt = Some(ToolbarGfx {
                    d2d,
                    favicons: HashMap::new(),
                    last_w: ww,
                    last_h: wh,
                    last_light: cfg.is_light,
                    last_pill: as_pill,
                });
            }
        }
        let Some(gfx) = opt.as_mut() else {
            return;
        };

        if gfx.last_light != cfg.is_light || gfx.last_pill != as_pill {
            gfx.last_light = cfg.is_light;
            gfx.last_pill = as_pill;
            apply_glass_style(hwnd, cfg.is_light, as_pill);
        }
        if gfx.last_w != ww || gfx.last_h != wh || reposition {
            SetWindowPos(hwnd, std::ptr::null_mut(), wx, wy, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
            if gfx.last_w != ww || gfx.last_h != wh {
                gfx.d2d.resize(ww as u32, wh as u32);
                gfx.last_w = ww;
                gfx.last_h = wh;
            }
        }

        let links = active_links(&cfg);
        if !as_pill {
            for (_, url) in &links {
                let dom = home_tools::extract_domain(url);
                if !dom.is_empty() && !gfx.favicons.contains_key(&dom) {
                    if let Some(bytes) = home_tools::load_cached_favicon(&dom) {
                        if let Some(bmp) = gfx.d2d.decode_bitmap(&bytes, 24, 24) {
                            gfx.favicons.insert(dom, bmp);
                        }
                    }
                }
            }
        }

        let t = if cfg.is_light { Theme::light() } else { Theme::dark() };
        let d2d = &mut gfx.d2d;
        d2d.set_scale(s);
        let bg = if as_pill {
            if cfg.is_light { t.main_bg.with_alpha(0.62) } else { t.main_bg.with_alpha(0.50) }
        } else if cfg.is_light {
            t.main_bg.with_alpha(0.90)
        } else {
            t.main_bg.with_alpha(0.78)
        };
        d2d.begin(bg);

        if as_pill {
            let grip = t.accent.with_alpha(0.70);
            if cfg.edge == "top" {
                d2d.fill_rounded((lw - 28.0) * 0.5, (lh - 3.0) * 0.5, 28.0, 3.0, 1.5, grip);
            } else {
                d2d.fill_rounded((lw - 3.0) * 0.5, (lh - 28.0) * 0.5, 3.0, 28.0, 1.5, grip);
            }
            let _ = d2d.end();
            return;
        }

        let is_top = cfg.edge == "top";
        let fg = t.text_bright;
        let dim = t.text_dim;
        let accent = t.accent;

        for h in &hits {
            if hover_hit.as_ref() == Some(&h.kind) && h.kind != ToolbarHit::Orb {
                d2d.fill_rounded(h.x, h.y, h.w, h.h, 5.0, t.ctrl_hover);
            }
        }

        // 1. Crisp 40px RAM % Ring Orb with subtle sky-blue gradient + 60 FPS sweep/pulse Boost animation
        if let Some(orb) = hits.first() {
            let ocx = orb.x + orb.w * 0.5;
            let ocy = orb.y + orb.h * 0.5;
            let orad = 16.5;

            let (disp_pct, spin_rad, ring_sw, pulse_ring) = if let Some(t0) = boost_start {
                let prog = (t0.elapsed().as_secs_f32() / BOOST_ANIM_SECS).clamp(0.0, 1.0);
                let ease = ease_out_cubic(prog);
                let tgt = if boost_to > 0 { boost_to } else { ram_pct };
                let from = boost_from as f32;
                let p = if prog < 0.42 {
                    from * (1.0 - (prog / 0.42) * 0.72)
                } else {
                    let k = ease_out_cubic((prog - 0.42) / 0.58);
                    from * 0.28 + (tgt as f32 - from * 0.28) * k
                };
                let sw = 3.0 + (prog * std::f32::consts::PI).sin() * 1.4;
                let pr = (prog * std::f32::consts::PI).sin();
                (p.round().clamp(0.0, 100.0) as u32, ease * std::f32::consts::TAU * 2.0, sw, pr)
            } else {
                (ram_pct.min(100), 0.0, 3.0, 0.0)
            };

            if pulse_ring > 0.02 {
                d2d.fill_circle(ocx, ocy, orad + 2.0, Rgba::rgb(56, 189, 248).with_alpha(pulse_ring * 0.22));
            } else {
                d2d.fill_circle(ocx, ocy, orad - 1.2, Rgba::rgb(14, 165, 233).with_alpha(0.09));
            }
            d2d.stroke_circle(ocx, ocy, orad, t.ctrl_hover, ring_sw);
            let pct = disp_pct.min(100);
            if pct > 0 {
                let segs = ((pct as f32 / 100.0) * 28.0).ceil().max(1.0) as usize;
                let total_swp = (pct as f32 / 100.0) * std::f32::consts::TAU;
                let step = total_swp / segs as f32;
                let base_a = -std::f32::consts::FRAC_PI_2 + spin_rad;
                for idx in 0..segs {
                    let f = idx as f32 / segs.max(1) as f32;
                    let rr = (14.0 + (125.0 - 14.0) * f).round() as u8;
                    let gg = (165.0 + (211.0 - 165.0) * f).round() as u8;
                    let bb = (233.0 + (252.0 - 233.0) * f).round() as u8;
                    let a0 = base_a + idx as f32 * step;
                    let a1 = a0 + step + 0.03;
                    d2d.stroke_arc(
                        (ocx + a0.cos() * orad, ocy + a0.sin() * orad),
                        (ocx + a1.cos() * orad, ocy + a1.sin() * orad),
                        orad,
                        orad,
                        false,
                        true,
                        Rgba::rgb(rr, gg, bb),
                        ring_sw,
                    );
                }
            }
            d2d.draw_text(&format!("{pct}%"), orb.x, orb.y, orb.w, orb.h, 11.0, fg, true, TextAlign::Center, true);
        }

        // 2. Clean 2-line readable network speed (value + ↑/↓ KB/s or MB/s)
        let (up_v, up_u) = home_tools::format_speed_pair(up_bps, "↑");
        let (dn_v, dn_u) = home_tools::format_speed_pair(dn_bps, "↓");
        if is_top {
            d2d.draw_text(&up_v, 52.0, 10.0, 40.0, 15.0, 10.5, fg, true, TextAlign::Center, true);
            d2d.draw_text(&up_u, 52.0, 25.0, 40.0, 13.0, 8.2, dim, false, TextAlign::Center, true);
            d2d.draw_text(&dn_v, 94.0, 10.0, 40.0, 15.0, 10.5, fg, true, TextAlign::Center, true);
            d2d.draw_text(&dn_u, 94.0, 25.0, 40.0, 13.0, 8.2, dim, false, TextAlign::Center, true);
            d2d.draw_line(139.0, 11.0, 139.0, lh - 11.0, t.divider, 1.0);
        } else {
            d2d.draw_text(&up_v, 2.0, 56.0, lw - 4.0, 14.0, 10.4, fg, true, TextAlign::Center, true);
            d2d.draw_text(&up_u, 2.0, 70.0, lw - 4.0, 12.0, 8.0, dim, false, TextAlign::Center, true);
            d2d.draw_text(&dn_v, 2.0, 86.0, lw - 4.0, 14.0, 10.4, fg, true, TextAlign::Center, true);
            d2d.draw_text(&dn_u, 2.0, 100.0, lw - 4.0, 12.0, 8.0, dim, false, TextAlign::Center, true);
            d2d.draw_line(10.0, 119.0, lw - 10.0, 119.0, t.divider, 1.0);
        }

        // 3. Pinned Circle to Search + Music Search, all Home shortcuts, crisp favicons, Smart Search, Menu
        let mut sep_links_drawn = false;
        let mut sep_search_drawn = false;
        for h in &hits {
            let cx = (h.x + h.w * 0.5).round();
            let cy = (h.y + h.h * 0.5).round();
            let col = if hover_hit.as_ref() == Some(&h.kind) { accent } else { fg };
            match &h.kind {
                ToolbarHit::MusicSearch => {
                    // Clean modern song-finder icon: sleek beamed eighth-note + subtle spark dot
                    let mc = if hover_hit.as_ref() == Some(&h.kind) {
                        Rgba::rgb(248, 113, 113)
                    } else {
                        col
                    };
                    d2d.fill_circle(cx - 3.6, cy + 4.2, 2.4, mc);
                    d2d.fill_circle(cx + 3.6, cy + 2.8, 2.4, mc);
                    d2d.draw_line(cx - 1.5, cy + 3.8, cx - 1.5, cy - 5.2, mc, 1.55);
                    d2d.draw_line(cx + 5.7, cy + 2.4, cx + 5.7, cy - 6.6, mc, 1.55);
                    d2d.draw_line(cx - 1.9, cy - 5.0, cx + 6.1, cy - 6.4, mc, 2.0);
                    d2d.fill_circle(cx - 5.6, cy - 3.4, 1.0, Rgba::rgb(56, 189, 248));
                }
                ToolbarHit::Shortcut(id) => draw_shortcut_glyph(d2d, id, cx, cy, col),
                ToolbarHit::QuickLink(i) => {
                    if !sep_links_drawn {
                        sep_links_drawn = true;
                        if is_top {
                            d2d.draw_line(h.x - 5.0, 11.0, h.x - 5.0, lh - 11.0, t.divider, 1.0);
                        } else {
                            d2d.draw_line(10.0, h.y - 5.5, lw - 10.0, h.y - 5.5, t.divider, 1.0);
                        }
                    }
                    if let Some((lbl, url)) = links.get(*i) {
                        let dom = home_tools::extract_domain(url);
                        if let Some(bmp) = gfx.favicons.get(&dom) {
                            d2d.draw_bitmap(bmp, (cx - 9.0).round(), (cy - 9.0).round(), 18.0, 18.0);
                        } else {
                            let ch = lbl
                                .chars()
                                .next()
                                .or_else(|| dom.chars().next())
                                .unwrap_or('?')
                                .to_ascii_uppercase()
                                .to_string();
                            d2d.fill_rounded(cx - 9.0, cy - 9.0, 18.0, 18.0, 3.0, t.ctrl_bg);
                            d2d.draw_text(&ch, cx - 9.0, cy - 9.0, 18.0, 18.0, 10.2, fg, true, TextAlign::Center, true);
                        }
                    }
                }
                ToolbarHit::SmartSearch => {
                    if !sep_search_drawn {
                        sep_search_drawn = true;
                        if is_top {
                            d2d.draw_line(h.x - 5.0, 11.0, h.x - 5.0, lh - 11.0, t.divider, 1.0);
                        } else {
                            d2d.draw_line(10.0, h.y - 5.5, lw - 10.0, h.y - 5.5, t.divider, 1.0);
                        }
                    }
                    let scol = if hover_hit.as_ref() == Some(&h.kind) {
                        Rgba::rgb(125, 211, 252)
                    } else {
                        Rgba::rgb(56, 189, 248)
                    };
                    d2d.stroke_circle(cx - 1.5, cy - 1.5, 5.2, scol, 1.85);
                    d2d.draw_line(cx + 2.3, cy + 2.3, cx + 6.5, cy + 6.5, scol, 2.0);
                }
                ToolbarHit::Menu => {
                    for d in [-5.0, 0.0, 5.0] {
                        d2d.fill_circle(cx + d, cy, 1.5, dim);
                    }
                }
                _ => {}
            }
        }

        let _ = d2d.end();
    });
}

fn draw_shortcut_glyph(d2d: &mut D2d, id: &str, cx: f32, cy: f32, col: Rgba) {
    // Clean uniform 1.55px vector icons aligned to integer centers (~15px bounding box).
    let sw = 1.55;
    match id {
        "cts" => {
            let o = 6.5;
            let l = 2.8;
            d2d.stroke_polyline(&[(cx - o, cy - o + l), (cx - o, cy - o), (cx - o + l, cy - o)], col, sw);
            d2d.stroke_polyline(&[(cx + o - l, cy - o), (cx + o, cy - o), (cx + o, cy - o + l)], col, sw);
            d2d.stroke_polyline(&[(cx - o, cy + o - l), (cx - o, cy + o), (cx - o + l, cy + o)], col, sw);
            d2d.stroke_polyline(&[(cx + o - l, cy + o), (cx + o, cy + o), (cx + o, cy + o - l)], col, sw);
            d2d.stroke_circle(cx - 0.8, cy - 0.8, 2.7, col, sw);
            d2d.draw_line(cx + 1.2, cy + 1.2, cx + 3.2, cy + 3.2, col, sw);
        }
        "bing" => {
            d2d.draw_text("文A", cx - 13.0, cy - 9.0, 26.0, 18.0, 11.4, col, true, TextAlign::Center, true);
        }
        "calc" => {
            // Minimalist crisp calculator frame + display bar + clean 2x2 dot keys
            d2d.stroke_rounded(cx - 5.5, cy - 6.8, 11.0, 13.6, 2.0, col, sw);
            d2d.draw_line(cx - 3.0, cy - 3.4, cx + 3.0, cy - 3.4, col, 1.8);
            for (dx, dy) in [(-2.4, 0.8), (2.4, 0.8), (-2.4, 3.8), (2.4, 3.8)] {
                d2d.fill_circle(cx + dx, cy + dy, 1.05, col);
            }
        }
        "shots" => {
            // Clean gallery/image icon: rounded frame + mountain ridge + sun dot
            d2d.stroke_rounded(cx - 6.8, cy - 5.2, 13.6, 10.4, 1.8, col, sw);
            d2d.fill_circle(cx - 3.0, cy - 1.8, 1.2, col);
            d2d.stroke_polyline(
                &[(cx - 5.5, cy + 3.6), (cx - 1.5, cy - 0.6), (cx + 1.8, cy + 2.4), (cx + 3.6, cy + 0.6), (cx + 5.8, cy + 3.6)],
                col,
                1.35,
            );
        }
        "snip" => {
            d2d.stroke_circle(cx - 3.8, cy - 3.2, 1.9, col, sw);
            d2d.stroke_circle(cx - 3.8, cy + 3.2, 1.9, col, sw);
            d2d.draw_line(cx - 2.0, cy - 2.0, cx + 6.0, cy + 3.8, col, sw);
            d2d.draw_line(cx - 2.0, cy + 2.0, cx + 6.0, cy - 3.8, col, sw);
        }
        "notepad" => {
            d2d.stroke_rounded(cx - 5.4, cy - 6.8, 10.8, 13.6, 1.8, col, sw);
            d2d.draw_line(cx - 2.8, cy - 3.0, cx + 2.8, cy - 3.0, col, 1.35);
            d2d.draw_line(cx - 2.8, cy + 0.2, cx + 2.8, cy + 0.2, col, 1.35);
            d2d.draw_line(cx - 2.8, cy + 3.4, cx + 1.0, cy + 3.4, col, 1.35);
        }
        "recorder" => {
            d2d.stroke_rounded(cx - 2.2, cy - 6.4, 4.4, 7.6, 2.2, col, sw);
            d2d.stroke_arc((cx - 4.8, cy - 1.0), (cx + 4.8, cy - 1.0), 4.8, 4.8, false, false, col, sw);
            d2d.draw_line(cx, cy + 3.8, cx, cy + 6.4, col, sw);
            d2d.draw_line(cx - 2.4, cy + 6.4, cx + 2.4, cy + 6.4, col, sw);
        }
        "calendar" => {
            d2d.stroke_rounded(cx - 6.2, cy - 5.2, 12.4, 11.4, 1.6, col, sw);
            d2d.draw_line(cx - 6.2, cy - 1.8, cx + 6.2, cy - 1.8, col, 1.35);
            d2d.draw_line(cx - 2.8, cy - 6.8, cx - 2.8, cy - 3.8, col, sw);
            d2d.draw_line(cx + 2.8, cy - 6.8, cx + 2.8, cy - 3.8, col, sw);
            d2d.fill_circle(cx - 2.2, cy + 1.8, 1.05, col);
            d2d.fill_circle(cx + 2.2, cy + 1.8, 1.05, col);
        }
        _ => {
            d2d.stroke_polyline(
                &[(cx - 6.4, cy), (cx - 3.0, cy), (cx - 1.2, cy - 5.2), (cx + 1.2, cy + 5.0), (cx + 3.0, cy), (cx + 6.4, cy)],
                col,
                1.6,
            );
        }
    }
}

fn sync_timers(hwnd: HWND) {
    let (enabled, expanded, temp_hidden, spinning, anim_slide) = {
        let rt = runtime().lock().unwrap();
        (
            rt.cfg.enabled,
            rt.expanded,
            rt.temp_hidden,
            rt.spinning,
            (rt.slide_t - rt.slide_target).abs() > 0.005,
        )
    };
    unsafe {
        if enabled && expanded && !temp_hidden {
            let _ = net_tracker().lock().unwrap().sample_bytes_per_sec();
            SetTimer(hwnd, TIMER_NET, 1000, None);
        } else {
            KillTimer(hwnd, TIMER_NET);
            net_tracker().lock().unwrap().reset();
        }
        if spinning {
            SetTimer(hwnd, TIMER_SPIN, 16, None);
        } else {
            KillTimer(hwnd, TIMER_SPIN);
        }
        if anim_slide {
            SetTimer(hwnd, TIMER_SLIDE, 16, None);
        } else {
            KillTimer(hwnd, TIMER_SLIDE);
        }
    }
}

fn hit_test_local(lx: f32, ly: f32) -> Option<ToolbarHit> {
    let rt = runtime().lock().unwrap();
    rt.hits
        .iter()
        .find(|h| lx >= h.x && lx <= h.x + h.w && ly >= h.y && ly <= h.y + h.h)
        .map(|h| h.kind.clone())
}

unsafe fn show_dock_menu(hwnd: HWND) {
    let (edge, auto_hide, cbs) = {
        let rt = runtime().lock().unwrap();
        (rt.cfg.edge.clone(), rt.cfg.auto_hide, rt.cbs.clone())
    };
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let wide = |t: &str| t.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    AppendMenuW(menu, MF_STRING | if edge == "top" { MF_CHECKED } else { MF_UNCHECKED }, MENU_TOP, wide("Dock to Top").as_ptr());
    AppendMenuW(menu, MF_STRING | if edge == "left" { MF_CHECKED } else { MF_UNCHECKED }, MENU_LEFT, wide("Dock to Left").as_ptr());
    AppendMenuW(menu, MF_STRING | if edge == "right" { MF_CHECKED } else { MF_UNCHECKED }, MENU_RIGHT, wide("Dock to Right").as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING | if auto_hide { MF_CHECKED } else { MF_UNCHECKED }, MENU_AUTOHIDE, wide("Auto-hide pill").as_ptr());
    AppendMenuW(menu, MF_STRING, MENU_OPEN_NEXUS, wide("Open Nexus").as_ptr());
    AppendMenuW(menu, MF_STRING, MENU_HIDE, wide("Hide Toolbar").as_ptr());

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, std::ptr::null());
    DestroyMenu(menu);

    match cmd as usize {
        MENU_TOP | MENU_LEFT | MENU_RIGHT => {
            let next_edge = match cmd as usize {
                MENU_TOP => "top",
                MENU_LEFT => "left",
                _ => "right",
            };
            let off = {
                let mut rt = runtime().lock().unwrap();
                rt.cfg.edge = next_edge.to_string();
                rt.cfg.offset
            };
            if let Some(c) = cbs {
                (c.on_layout_changed)(next_edge.to_string(), off, auto_hide);
            }
            render_toolbar(hwnd, true);
        }
        MENU_AUTOHIDE => {
            let (e, off, next_ah) = {
                let mut rt = runtime().lock().unwrap();
                rt.cfg.auto_hide = !rt.cfg.auto_hide;
                if rt.cfg.auto_hide {
                    rt.expanded = false;
                    rt.slide_target = 0.0;
                } else {
                    rt.expanded = true;
                    rt.showing_pill = false;
                    rt.slide_t = 1.0;
                    rt.slide_target = 1.0;
                }
                (rt.cfg.edge.clone(), rt.cfg.offset, rt.cfg.auto_hide)
            };
            if let Some(c) = cbs {
                (c.on_layout_changed)(e, off, next_ah);
            }
            render_toolbar(hwnd, true);
            sync_timers(hwnd);
        }
        MENU_OPEN_NEXUS => {
            if let Some(c) = cbs {
                (c.on_open_nexus)();
            }
        }
        MENU_HIDE => {
            if let Some(c) = cbs {
                (c.on_hide_toolbar)();
            }
        }
        _ => {}
    }
}

fn spawn_pill_thread() {
    thread::spawn(|| unsafe {
        // Initialize COM on the toolbar thread so WIC favicon decoding always succeeds.
        let com_ok = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
        .is_ok();
        let class_name: Vec<u16> = "NexusEdgeToolbarV22Glass4\0".encode_utf16().collect();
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

        let screen = GetDC(std::ptr::null_mut());
        let dpi = GetDeviceCaps(screen, LOGPIXELSX as i32);
        ReleaseDC(std::ptr::null_mut(), screen);
        let s: f32 = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };

        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            54,
            240,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        let should_show = {
            let mut rt = runtime().lock().unwrap();
            if !rt.cfg.enabled {
                DestroyWindow(hwnd);
                return;
            }
            rt.hwnd = hwnd as isize;
            rt.scale = s;
            rt.expanded = !rt.cfg.auto_hide;
            rt.showing_pill = rt.cfg.auto_hide;
            rt.slide_t = if rt.expanded { 1.0 } else { 0.0 };
            rt.slide_target = rt.slide_t;
            !rt.temp_hidden
        };

        render_toolbar(hwnd, true);
        if should_show {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            sync_timers(hwnd);
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        GFX.with(|c| {
            *c.borrow_mut() = None;
        });
        if com_ok {
            windows::Win32::System::Com::CoUninitialize();
        }
        let mut rt = runtime().lock().unwrap();
        rt.hwnd = 0;
        rt.hover_hit = None;
        rt.spinning = false;
        rt.boost_start = None;
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_VISIBILITY => {
            if wparam != 0 {
                render_toolbar(hwnd, true);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            } else {
                ShowWindow(hwnd, SW_HIDE);
            }
            sync_timers(hwnd);
            0
        }
        WM_APP_REFRESH => {
            let hidden = runtime().lock().unwrap().temp_hidden;
            render_toolbar(hwnd, true);
            if !hidden {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            sync_timers(hwnd);
            0
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            render_toolbar(hwnd, true);
            0
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let hit = hit_test_local(lx, ly);
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let mut rc: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut rc);
            {
                let mut rt = runtime().lock().unwrap();
                rt.mouse_down = true;
                rt.dragging = false;
                rt.down_screen = (pt.x, pt.y);
                rt.win_start = (rc.left, rc.top);
                rt.down_hit = hit;
            }
            SetCapture(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let (is_down, was_drag, ds, ws) = {
                let rt = runtime().lock().unwrap();
                (rt.mouse_down, rt.dragging, rt.down_screen, rt.win_start)
            };
            if is_down {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let dx = pt.x - ds.0;
                let dy = pt.y - ds.1;
                if was_drag || dx.abs().max(dy.abs()) >= 5 {
                    runtime().lock().unwrap().dragging = true;
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        ws.0 + dx,
                        ws.1 + dy,
                        0,
                        0,
                        SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    return 0;
                }
            }
            let cur_hit = hit_test_local(lx, ly);
            let (expand_now, need_redraw) = {
                let mut rt = runtime().lock().unwrap();
                let exp = !rt.expanded && rt.cfg.auto_hide;
                if exp {
                    rt.expanded = true;
                    rt.showing_pill = false;
                    rt.slide_t = 0.0;
                    rt.slide_target = 1.0;
                }
                rt.leave_ticks = 0;
                let changed = rt.hover_hit != cur_hit;
                rt.hover_hit = cur_hit;
                (exp, changed)
            };
            if expand_now {
                // Resize once from tiny pill → full toolbar, then slide out cleanly via (x, y)!
                render_toolbar(hwnd, true);
                sync_timers(hwnd);
            } else if need_redraw {
                render_toolbar(hwnd, false);
            }
            SetTimer(hwnd, TIMER_HOVER, 100, None);
            0
        }
        WM_LBUTTONUP => {
            let (was_drag, down_hit, cfg_links, cbs) = {
                let mut rt = runtime().lock().unwrap();
                let d = rt.dragging;
                let h = rt.down_hit.clone();
                rt.mouse_down = false;
                rt.dragging = false;
                rt.down_hit = None;
                (d, h, active_links(&rt.cfg), rt.cbs.clone())
            };
            ReleaseCapture();
            if was_drag {
                let mut rc: RECT = std::mem::zeroed();
                if GetWindowRect(hwnd, &mut rc) != 0 {
                    let cx = (rc.left + rc.right) / 2;
                    let cy = (rc.top + rc.bottom) / 2;
                    let work = current_work_area(POINT { x: cx, y: cy });
                    let (new_edge, new_off) = snap_to_nearest_edge(cx, cy, work);
                    let ah = {
                        let mut rt = runtime().lock().unwrap();
                        rt.cfg.edge = new_edge.to_string();
                        rt.cfg.offset = new_off;
                        rt.cfg.auto_hide
                    };
                    if let Some(c) = cbs {
                        (c.on_layout_changed)(new_edge.to_string(), new_off, ah);
                    }
                    render_toolbar(hwnd, true);
                }
                return 0;
            }
            match down_hit {
                Some(ToolbarHit::Orb) => {
                    let start_spin = {
                        let mut rt = runtime().lock().unwrap();
                        if !rt.spinning {
                            rt.spinning = true;
                            rt.boost_start = Some(Instant::now());
                            rt.boost_from_ram = rt.ram_pct;
                            rt.boost_to_ram = rt.ram_pct;
                            true
                        } else {
                            false
                        }
                    };
                    if start_spin {
                        SetTimer(hwnd, TIMER_SPIN, 16, None);
                        thread::spawn(move || {
                            let rep = home_tools::boost_system();
                            let mut rt = runtime().lock().unwrap();
                            rt.boost_to_ram = rep.new_ram_pct;
                            rt.ram_pct = rep.new_ram_pct;
                        });
                    }
                }
                Some(ToolbarHit::MusicSearch) => {
                    crate::modules::circle_search::trigger_music_search();
                }
                Some(ToolbarHit::Shortcut(id)) => {
                    if id == "cts" {
                        if let Some(c) = cbs {
                            let f = c.on_circle_search;
                            thread::spawn(move || f());
                        }
                    } else if id == "bing" {
                        let br = runtime().lock().unwrap().cfg.browser.clone();
                        home_tools::open_quick_link_in("https://www.bing.com/translator", &br);
                    } else {
                        home_tools::launch_shortcut(&id);
                    }
                }
                Some(ToolbarHit::QuickLink(i)) => {
                    if let Some((_, url)) = cfg_links.get(i) {
                        let br = runtime().lock().unwrap().cfg.browser.clone();
                        home_tools::open_quick_link_in(url, &br);
                    }
                }
                Some(ToolbarHit::SmartSearch) => {
                    let mut rc: RECT = std::mem::zeroed();
                    if GetWindowRect(hwnd, &mut rc) != 0 {
                        let (edge, scale, is_light, browser, btn_rect) = {
                            let rt = runtime().lock().unwrap();
                            let br = rt
                                .hits
                                .iter()
                                .find(|h| h.kind == ToolbarHit::SmartSearch)
                                .map(|h| (h.x.round() as i32, h.y.round() as i32, h.w.round() as i32, h.h.round() as i32));
                            (rt.cfg.edge.clone(), rt.scale, rt.cfg.is_light, rt.cfg.browser.clone(), br)
                        };
                        let (ax, ay, aw, ah) = if let Some((bx, by, bw, bh)) = btn_rect {
                            (rc.left + bx, rc.top + by, bw, bh)
                        } else {
                            (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
                        };
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                        let on_pick: Arc<dyn Fn(String) + Send + Sync> = Arc::new(|new_b| {
                            runtime().lock().unwrap().cfg.browser = new_b.clone();
                            crate::modules::circle_search::save_home_browser(new_b);
                        });
                        super::smart_popup::toggle(&edge, ax, ay, aw, ah, scale, is_light, &browser, on_pick);
                    }
                }
                Some(ToolbarHit::Menu) => show_dock_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_SLIDE {
                let (done, collapse_to_pill) = {
                    let mut rt = runtime().lock().unwrap();
                    let diff = rt.slide_target - rt.slide_t;
                    let step = 0.14;
                    if diff.abs() <= step {
                        rt.slide_t = rt.slide_target;
                        let col = !rt.expanded && rt.cfg.auto_hide;
                        if col {
                            rt.showing_pill = true;
                        }
                        (true, col)
                    } else {
                        rt.slide_t += diff.signum() * step;
                        (false, false)
                    }
                };
                if collapse_to_pill {
                    KillTimer(hwnd, TIMER_SLIDE);
                    render_toolbar(hwnd, true);
                } else {
                    position_only(hwnd);
                    if done {
                        KillTimer(hwnd, TIMER_SLIDE);
                    }
                }
            } else if wparam == TIMER_NET {
                let (up, dn) = net_tracker().lock().unwrap().sample_bytes_per_sec();
                let (ram, _, _) = home_tools::read_ram_snapshot();
                {
                    let mut rt = runtime().lock().unwrap();
                    rt.up_bps = up;
                    rt.dn_bps = dn;
                    if !rt.spinning {
                        rt.ram_pct = ram;
                    }
                }
                render_toolbar(hwnd, false);
            } else if wparam == TIMER_SPIN {
                let done = {
                    let rt = runtime().lock().unwrap();
                    rt.boost_start
                        .map(|t0| t0.elapsed().as_secs_f32() >= BOOST_ANIM_SECS)
                        .unwrap_or(true)
                };
                if done {
                    let mut rt = runtime().lock().unwrap();
                    rt.spinning = false;
                    rt.boost_start = None;
                    KillTimer(hwnd, TIMER_SPIN);
                }
                render_toolbar(hwnd, false);
            } else if wparam == TIMER_HOVER {
                let mut pt = POINT { x: 0, y: 0 };
                let mut rc: RECT = std::mem::zeroed();
                if GetCursorPos(&mut pt) != 0 && GetWindowRect(hwnd, &mut rc) != 0 {
                    let inside = pt.x >= rc.left && pt.x <= rc.right && pt.y >= rc.top && pt.y <= rc.bottom;
                    if inside {
                        runtime().lock().unwrap().leave_ticks = 0;
                    } else {
                        let (collapse, clear_hov) = {
                            let mut rt = runtime().lock().unwrap();
                            let ch = rt.hover_hit.is_some();
                            rt.hover_hit = None;
                            rt.leave_ticks = rt.leave_ticks.saturating_add(1);
                            let col = rt.cfg.auto_hide && rt.expanded && !rt.mouse_down && !super::smart_popup::is_open() && rt.leave_ticks >= 4;
                            if col {
                                rt.expanded = false;
                                rt.slide_target = 0.0;
                                rt.leave_ticks = 0;
                            }
                            (col, ch)
                        };
                        if collapse {
                            KillTimer(hwnd, TIMER_HOVER);
                            sync_timers(hwnd);
                        } else if clear_hov {
                            KillTimer(hwnd, TIMER_HOVER);
                            render_toolbar(hwnd, false);
                        }
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            super::smart_popup::close_if_open();
            KillTimer(hwnd, TIMER_NET);
            KillTimer(hwnd, TIMER_HOVER);
            KillTimer(hwnd, TIMER_SPIN);
            KillTimer(hwnd, TIMER_SLIDE);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_toolbar_to_nearest_top_left_or_right_edge() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(snap_to_nearest_edge(1890, 516, work).0, "right");
        assert_eq!(snap_to_nearest_edge(24, 516, work).0, "left");
        assert_eq!(snap_to_nearest_edge(960, 18, work).0, "top");
        let (edge, off) = snap_to_nearest_edge(1900, 1000, work);
        assert_eq!(edge, "right");
        assert!((off - 0.92).abs() < 0.001);
    }

    #[test]
    fn toolbar_is_54px_readable_while_collapsed_pill_stays_9x48() {
        let cfg = ToolbarConfig::default();
        let (bw, bh, _) = compute_layout(&cfg, false);
        assert_eq!(bw, 54.0);
        assert!(bh > 350.0 && bh < 460.0, "expected readable height for pinned cts+music+shortcuts+search, got {bh}");

        let (pw, ph, _) = compute_layout(&cfg, true);
        assert_eq!(pw, 9.0);
        assert_eq!(ph, 48.0);
    }
}
