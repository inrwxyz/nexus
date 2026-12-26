// cs/trigger_pill.rs — Opaque anodized metal edge-docking toolbar (Dark & Light matching Inex Link).
// Layout/geometry lives in `trigger_pill_layout.rs`; Win32 menu/wnd_proc lives in `trigger_pill_wnd.rs`.

#[path = "trigger_pill_apps.rs"]
mod apps_rail;
#[path = "trigger_pill_layout.rs"]
mod layout;
#[path = "trigger_pill_render.rs"]
mod render;
#[path = "trigger_pill_wnd.rs"]
mod wnd;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, KillTimer, PostMessageW, SetTimer, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, WM_APP, WM_CLOSE,
};

use layout::{
    active_links, apply_chrome_style, compute_layout, compute_pos, current_work_area,
    ease_out_cubic, monitor_scale_for_hwnd,
};
#[cfg(test)]
use layout::snap_to_nearest_edge;
use crate::modules::{app_icons, home_tools::{self, NetSpeedTracker}};
use crate::settings::PinnedApp;
use crate::ui::d2d::D2d;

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

const BAR_W: f32 = 54.0;
const BAR_H_TOP: f32 = 50.0;
const PILL_THICKNESS: f32 = 4.0;
const PILL_LENGTH: f32 = 44.0;
const BOOST_ANIM_SECS: f32 = 1.25;

#[derive(Debug, Clone)]
pub struct ToolbarConfig {
    pub enabled: bool,
    pub edge: String, // "right" | "left" | "top"
    pub offset: f32,  // 0.08..=0.92
    pub auto_hide: bool,
    pub is_light: bool,
    pub quick_links_enabled: bool,
    pub apps_enabled: bool,
    pub pinned_apps: Vec<PinnedApp>,
    pub apps_rail_visible: u8,
    pub shortcuts: Vec<String>,
    pub quick_links_browser: String,
    pub search_browser: String,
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
            apps_enabled: false,
            pinned_apps: Vec::new(),
            apps_rail_visible: 8,
            shortcuts: vec![
                "cts".to_string(),
                "bing".to_string(),
                "calc".to_string(),
                "shots".to_string(),
                "notepad".to_string(),
            ],
            quick_links_browser: String::new(),
            search_browser: String::new(),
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
    pub on_open_add_app: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ToolbarHit {
    Orb,
    MusicSearch,
    AppsLauncher,
    Shortcut(String),
    QuickLink(usize),
    SmartSearch,
    Menu,
}

#[derive(Debug, Clone)]
pub(crate) struct HitZone {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: ToolbarHit,
}

struct PillRuntime {
    cfg: ToolbarConfig,
    cbs: Option<ToolbarCallbacks>,
    temp_hidden: bool,
    hwnd: isize,
    scale: f32,
    expanded: bool,
    showing_pill: bool,
    slide_t: f32,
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
    ui_icons: HashMap<String, ID2D1Bitmap>,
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
        on_open_add_app: Arc::new(|| {}),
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
        wnd::spawn_pill_thread();
    } else if !cfg.enabled && hwnd != 0 {
        unsafe {
            PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
        }
    } else if cfg.enabled && hwnd != 0 {
        apps_rail::sync_if_open(cfg.is_light, cfg.pinned_apps.clone(), cfg.apps_rail_visible);
        if !cfg.apps_enabled {
            apps_rail::close_if_open();
        }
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

unsafe fn position_only(hwnd: HWND) {
    let (cfg, slide_t, as_pill, prev_s) = {
        let rt = runtime().lock().unwrap();
        (rt.cfg.clone(), rt.slide_t, rt.showing_pill, rt.scale)
    };
    let s = monitor_scale_for_hwnd(hwnd, prev_s);
    let (lw, lh, _) = compute_layout(&cfg, as_pill);
    let ww = (lw * s).round().max(1.0) as i32;
    let wh = (lh * s).round().max(1.0) as i32;
    let mut rc: RECT = std::mem::zeroed();
    let _ = GetWindowRect(hwnd, &mut rc);
    let work = current_work_area(POINT { x: (rc.left + rc.right) / 2, y: (rc.top + rc.bottom) / 2 });
    let (wx, wy) = compute_pos(work, &cfg.edge, cfg.offset, ww, wh, slide_t, as_pill);
    SetWindowPos(hwnd, std::ptr::null_mut(), wx, wy, 0, 0, SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE);
}

unsafe fn render_toolbar(hwnd: HWND, reposition: bool) {
    let (cfg, as_pill, hover_hit, ram_pct, boost_start, boost_from, boost_to, up_bps, dn_bps, slide_t, prev_s) = {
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
    let s = monitor_scale_for_hwnd(hwnd, prev_s);
    let (lw, lh, hits) = compute_layout(&cfg, as_pill);
    let ww = (lw * s).round().max(1.0) as i32;
    let wh = (lh * s).round().max(1.0) as i32;
    let paint_lw = ww as f32 / s;
    let paint_lh = wh as f32 / s;

    {
        let mut rt = runtime().lock().unwrap();
        rt.scale = s;
        rt.hits = hits
            .iter()
            .map(|h| HitZone { x: h.x * s, y: h.y * s, w: h.w * s, h: h.h * s, kind: h.kind.clone() })
            .collect();
    }

    let mut cur_rc: RECT = std::mem::zeroed();
    let got_rc = GetWindowRect(hwnd, &mut cur_rc) != 0;
    let (wx, wy) = if reposition || !got_rc {
        let work = current_work_area(POINT { x: (cur_rc.left + cur_rc.right) / 2, y: (cur_rc.top + cur_rc.bottom) / 2 });
        compute_pos(work, &cfg.edge, cfg.offset, ww, wh, slide_t, as_pill)
    } else {
        (cur_rc.left, cur_rc.top)
    };

    GFX.with(|cell| {
        let mut opt = cell.borrow_mut();
        if opt.is_none() {
            if let Ok(d2d) = D2d::new_alpha(hwnd as isize, ww as u32, wh as u32) {
                apply_chrome_style(hwnd, cfg.is_light, as_pill);
                let mut ui_icons = HashMap::new();
                for id in [
                    "cts", "music", "apps", "bing", "calc", "shots", "snip", "notepad",
                    "recorder", "calendar", "taskmgr", "search",
                ] {
                    if let Some(bmp) = app_icons::decode_embedded_icon(&d2d, id, 32) {
                        ui_icons.insert(id.to_string(), bmp);
                    }
                }
                *opt = Some(ToolbarGfx {
                    d2d,
                    favicons: HashMap::new(),
                    ui_icons,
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
            apply_chrome_style(hwnd, cfg.is_light, as_pill);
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

        render::paint_toolbar(
            &mut gfx.d2d,
            &gfx.favicons,
            &gfx.ui_icons,
            apps_rail::is_open(),
            &cfg,
            &links,
            &hits,
            hover_hit.as_ref(),
            as_pill,
            paint_lw,
            paint_lh,
            s,
            ram_pct,
            boost_start,
            boost_from,
            boost_to,
            up_bps,
            dn_bps,
            BOOST_ANIM_SECS,
        );
    });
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
    fn toolbar_is_54px_readable_while_collapsed_pill_stays_4x44() {
        let cfg = ToolbarConfig::default();
        let (bw, bh, _) = compute_layout(&cfg, false);
        assert_eq!(bw, 54.0);
        assert!(bh > 350.0 && bh < 460.0, "expected readable height for pinned cts+music+shortcuts+search, got {bh}");

        let (pw, ph, _) = compute_layout(&cfg, true);
        assert_eq!(pw, 4.0);
        assert_eq!(ph, 44.0);

        let mut cfg_apps = cfg;
        cfg_apps.apps_enabled = true;
        let (aw, ah, hits) = compute_layout(&cfg_apps, false);
        assert_eq!(aw, 54.0);
        assert!(ah > bh);
        assert!(hits.iter().any(|h| h.kind == ToolbarHit::AppsLauncher));
    }
}
