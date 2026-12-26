//! Edge-docking toolbar popup menu, Win32 thread pump, and wnd_proc.

use std::sync::Arc;
use std::thread;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetWindowRect,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage,
    ASFW_ANY, CS_HREDRAW, CS_VREDRAW, IDC_HAND, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    MSG, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, TPM_LEFTALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::apps_rail;
use super::layout::{active_links, current_work_area, snap_to_nearest_edge};
use super::{
    hit_test_local, net_tracker, position_only, render_toolbar, runtime, sync_timers, ToolbarHit,
    BOOST_ANIM_SECS, GFX, MENU_AUTOHIDE, MENU_HIDE, MENU_LEFT, MENU_OPEN_NEXUS, MENU_RIGHT,
    MENU_TOP, TIMER_HOVER, TIMER_NET, TIMER_SLIDE, TIMER_SPIN, WM_APP_REFRESH, WM_APP_VISIBILITY,
};
use crate::modules::home_tools;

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
    AppendMenuW(menu, MF_STRING, MENU_OPEN_NEXUS, wide("Open Inex Link").as_ptr());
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

pub(super) fn spawn_pill_thread() {
    thread::spawn(|| unsafe {
        let com_ok = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
        .is_ok();
        let class_name: Vec<u16> = "InexLinkEdgeToolbarV1\0".encode_utf16().collect();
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
                apps_rail::close_if_open();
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
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
            if msg == WM_DPICHANGED {
                let new_dpi = (wparam & 0xFFFF) as u32;
                if new_dpi > 0 {
                    runtime().lock().unwrap().scale = (new_dpi as f32 / 96.0).clamp(0.75, 3.0);
                }
            }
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
                Some(ToolbarHit::AppsLauncher) => {
                    let mut rc: RECT = std::mem::zeroed();
                    if GetWindowRect(hwnd, &mut rc) != 0 {
                        let (edge, scale, is_light, items, rail_vis, btn_rect, on_add) = {
                            let rt = runtime().lock().unwrap();
                            let br = rt
                                .hits
                                .iter()
                                .find(|h| h.kind == ToolbarHit::AppsLauncher)
                                .map(|h| (h.x.round() as i32, h.y.round() as i32, h.w.round() as i32, h.h.round() as i32));
                            let cb = rt.cbs.as_ref().map(|c| c.on_open_add_app.clone()).unwrap_or_else(|| Arc::new(|| {}));
                            (rt.cfg.edge.clone(), rt.scale, rt.cfg.is_light, rt.cfg.pinned_apps.clone(), rt.cfg.apps_rail_visible, br, cb)
                        };
                        let (ax, ay, aw, ah) = if let Some((bx, by, bw, bh)) = btn_rect {
                            (rc.left + bx, rc.top + by, bw, bh)
                        } else {
                            (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
                        };
                        let bar_rect = (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top);
                        let hwnd_i = hwnd as isize;
                        let on_closed: Arc<dyn Fn() + Send + Sync> = Arc::new(move || unsafe {
                            let _ = PostMessageW(hwnd_i as HWND, WM_APP_REFRESH, 0, 0);
                        });
                        apps_rail::toggle(&edge, bar_rect, ax, ay, aw, ah, scale, is_light, items, rail_vis, on_add, on_closed);
                        render_toolbar(hwnd, false);
                    }
                }
                Some(ToolbarHit::Shortcut(id)) => {
                    if id == "cts" {
                        if let Some(c) = cbs {
                            let f = c.on_circle_search;
                            thread::spawn(move || f());
                        }
                    } else if id == "bing" {
                        let br = runtime().lock().unwrap().cfg.quick_links_browser.clone();
                        home_tools::open_quick_link_in("https://www.bing.com/translator", &br);
                    } else {
                        home_tools::launch_shortcut(&id);
                    }
                    if runtime().lock().unwrap().cfg.auto_hide {
                        SetTimer(hwnd, TIMER_HOVER, 100, None);
                    }
                }
                Some(ToolbarHit::QuickLink(i)) => {
                    if let Some((_, url)) = cfg_links.get(i) {
                        let br = runtime().lock().unwrap().cfg.quick_links_browser.clone();
                        home_tools::open_quick_link_in(url, &br);
                    }
                    if runtime().lock().unwrap().cfg.auto_hide {
                        SetTimer(hwnd, TIMER_HOVER, 100, None);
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
                            (rt.cfg.edge.clone(), rt.scale, rt.cfg.is_light, rt.cfg.search_browser.clone(), br)
                        };
                        let (ax, ay, aw, ah) = if let Some((bx, by, bw, bh)) = btn_rect {
                            (rc.left + bx, rc.top + by, bw, bh)
                        } else {
                            (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
                        };
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                        let on_pick: Arc<dyn Fn(String) + Send + Sync> = Arc::new(|new_b| {
                            runtime().lock().unwrap().cfg.search_browser = new_b.clone();
                            crate::modules::circle_search::save_search_browser(new_b);
                        });
                        super::super::smart_popup::toggle(&edge, ax, ay, aw, ah, scale, is_light, &browser, on_pick);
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
                        let (collapse, clear_hov, keep_polling) = {
                            let mut rt = runtime().lock().unwrap();
                            let ch = rt.hover_hit.is_some();
                            rt.hover_hit = None;
                            let popup_open = super::super::smart_popup::is_open() || apps_rail::is_open();
                            if popup_open {
                                rt.leave_ticks = 0;
                            } else {
                                rt.leave_ticks = rt.leave_ticks.saturating_add(1);
                            }
                            let col = rt.cfg.auto_hide && rt.expanded && !rt.mouse_down && !popup_open && rt.leave_ticks >= 2;
                            if col {
                                rt.expanded = false;
                                rt.slide_target = 0.0;
                                rt.leave_ticks = 0;
                            }
                            let kp = rt.cfg.auto_hide && rt.expanded && !col;
                            (col, ch, kp)
                        };
                        if collapse {
                            KillTimer(hwnd, TIMER_HOVER);
                            sync_timers(hwnd);
                        } else if clear_hov {
                            if !keep_polling {
                                KillTimer(hwnd, TIMER_HOVER);
                            }
                            render_toolbar(hwnd, false);
                        } else if !keep_polling {
                            KillTimer(hwnd, TIMER_HOVER);
                        }
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            super::super::smart_popup::close_if_open();
            apps_rail::close_if_open();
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
