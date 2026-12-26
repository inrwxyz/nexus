// cs/smart_popup.rs — Compact side flyout Smart Search matching Inex Island Spotlight.
// Rendering lives in `smart_popup_render.rs`; verification shots live in `smart_popup_verify.rs`.

#[path = "smart_popup_render.rs"]
mod render;
#[path = "smart_popup_verify.rs"]
mod verify;

pub use verify::render_verify_shots;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use render::{calc_pos, redraw};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ValidateRect;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SetFocus, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LBUTTON,
    VK_RBUTTON, VK_RETURN, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowRect, GetWindowThreadProcessId, KillTimer,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, IDC_ARROW,
    MSG, SW_SHOW, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::modules::smart_search::{self, SmartItem, SmartKind};
use crate::ui::d2d::D2d;

pub(super) const POP_W: f32 = 256.0;
pub(super) const INPUT_H: f32 = 34.0;
pub(super) const ROW_H: f32 = 38.0;
pub(super) const MAX_ROWS: usize = 6;
pub(super) const ICON_BTN_X: f32 = 4.0;
pub(super) const ICON_BTN_W: f32 = 24.0;
pub(super) const ARROW_BTN_X: f32 = 28.0;
pub(super) const ARROW_BTN_W: f32 = 14.0;
pub(super) const CONTROLS_END_X: f32 = 44.0;
const TIMER_BLUR: usize = 1;

const WM_APP_CLOSE_NOW: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 11;
const WM_APP_ICON_READY: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 13;

type ReadyPopIcon = (String, Option<(u32, u32, Vec<u8>)>);

fn ready_icons() -> &'static Mutex<Vec<ReadyPopIcon>> {
    static Q: OnceLock<Mutex<Vec<ReadyPopIcon>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

pub(super) struct PopupState {
    hwnd: isize,
    edge: String,
    anchor_x: i32,
    anchor_y: i32,
    anchor_w: i32,
    anchor_h: i32,
    scale: f32,
    is_light: bool,
    active_browser: String,
    browser_mode: bool,
    show_browsers: bool,
    browsers: Vec<(String, String, String, String)>,
    query: String,
    items: Vec<SmartItem>,
    sel: usize,
    hover: Option<usize>,
    opened_at: Option<Instant>,
    verify_mode: bool,
    on_browser_pick: Option<Arc<dyn Fn(String) + Send + Sync>>,
}

pub(super) fn pstate() -> &'static Mutex<PopupState> {
    static PS: OnceLock<Mutex<PopupState>> = OnceLock::new();
    PS.get_or_init(|| {
        Mutex::new(PopupState {
            hwnd: 0,
            edge: "right".to_string(),
            anchor_x: 0,
            anchor_y: 0,
            anchor_w: 0,
            anchor_h: 0,
            scale: 1.0,
            is_light: false,
            active_browser: String::new(),
            browser_mode: false,
            show_browsers: false,
            browsers: Vec::new(),
            query: String::new(),
            items: Vec::new(),
            sel: 0,
            hover: None,
            opened_at: None,
            verify_mode: false,
            on_browser_pick: None,
        })
    })
}

type PopGfx = (D2d, i32, i32, HashMap<String, Option<ID2D1Bitmap>>, HashSet<String>);

thread_local! {
    pub(super) static POP_GFX: std::cell::RefCell<Option<PopGfx>> =
        const { std::cell::RefCell::new(None) };
}

pub(super) fn load_browsers() -> Vec<(String, String, String, String)> {
    smart_search::detect_installed_browsers()
        .into_iter()
        .map(|b| (b.id.to_string(), b.label.to_string(), b.short.to_string(), b.path.to_string_lossy().into_owned()))
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn toggle(
    edge: &str,
    ax: i32,
    ay: i32,
    aw: i32,
    ah: i32,
    scale: f32,
    is_light: bool,
    saved_browser_id: &str,
    on_browser_pick: Arc<dyn Fn(String) + Send + Sync>,
) {
    let existing = {
        let mut s = pstate().lock().unwrap();
        if s.hwnd != 0 {
            s.hwnd
        } else {
            let blist = load_browsers();
            let active = if !saved_browser_id.is_empty() && blist.iter().any(|x| x.0 == saved_browser_id) {
                saved_browser_id.to_string()
            } else {
                blist.first().map(|x| x.0.clone()).unwrap_or_default()
            };
            s.edge = edge.to_string();
            s.anchor_x = ax;
            s.anchor_y = ay;
            s.anchor_w = aw;
            s.anchor_h = ah;
            s.scale = scale;
            s.is_light = is_light;
            s.active_browser = active;
            s.browser_mode = false;
            s.show_browsers = false;
            s.browsers = blist;
            s.query.clear();
            s.items.clear();
            s.sel = 0;
            s.hover = None;
            s.opened_at = Some(Instant::now());
            s.verify_mode = false;
            s.on_browser_pick = Some(on_browser_pick);
            0
        }
    };
    if existing != 0 {
        unsafe {
            PostMessageW(existing as HWND, WM_APP_CLOSE_NOW, 0, 0);
        }
        return;
    }
    smart_search::warmup_async();
    spawn_popup();
}

pub fn is_open() -> bool {
    pstate().lock().unwrap().hwnd != 0
}

pub fn close_if_open() {
    let h = pstate().lock().unwrap().hwnd;
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_APP_CLOSE_NOW, 0, 0);
        }
    }
}

unsafe fn force_focus(hwnd: HWND) {
    let fg = GetForegroundWindow();
    let cur_tid = GetCurrentThreadId();
    let fg_tid = if !fg.is_null() {
        GetWindowThreadProcessId(fg, std::ptr::null_mut())
    } else {
        0
    };
    let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, 0x0001 | 0x0002);
    SetForegroundWindow(hwnd);
    SetFocus(hwnd);
    if attached {
        AttachThreadInput(cur_tid, fg_tid, 0);
    }
}

unsafe fn submit_active_or_web(hwnd: HWND) {
    let (picked, active_browser) = {
        let s = pstate().lock().unwrap();
        let p = s.items.get(s.sel).cloned().or_else(|| {
            let q = s.query.trim();
            if q.is_empty() {
                None
            } else {
                Some(SmartItem {
                    name: q.to_string(),
                    subtitle: String::new(),
                    target: smart_search::resolve_web_url(q),
                    kind: SmartKind::Web,
                })
            }
        });
        (p, s.active_browser.clone())
    };
    if let Some(it) = picked {
        smart_search::launch_item_in(&it, &active_browser);
        DestroyWindow(hwnd);
    }
}

pub(super) fn ensure_icon(
    hwnd: HWND,
    icons: &HashMap<String, Option<ID2D1Bitmap>>,
    pending: &mut HashSet<String>,
    key: &str,
    path: &str,
    kind: &SmartKind,
) {
    if !key.is_empty() && !icons.contains_key(key) && !path.is_empty() && pending.insert(key.to_string()) {
        let key_s = key.to_string();
        let path_s = path.to_string();
        let kind_c = kind.clone();
        let hwnd_i = hwnd as isize;
        crate::modules::app_icons::request_shell_icon_async(path_s, Some(kind_c), move |res| {
            {
                let mut q = ready_icons().lock().unwrap_or_else(|e| e.into_inner());
                if q.len() >= 128 {
                    q.remove(0);
                }
                q.push((key_s, res));
            }
            unsafe {
                let _ = PostMessageW(hwnd_i as HWND, WM_APP_ICON_READY, 0, 0);
            }
        });
    }
}

pub(super) fn drain_ready_icons() -> bool {
    let drained: Vec<ReadyPopIcon> = ready_icons()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain(..)
        .collect();
    if drained.is_empty() {
        return false;
    }
    let mut changed = false;
    POP_GFX.with(|cell| {
        if let Some((d2d, _, _, icons, pending)) = cell.borrow_mut().as_mut() {
            for (key, opt_px) in drained {
                pending.remove(&key);
                let bmp = opt_px.and_then(|(iw, ih, pbgra)| d2d.create_pbgra_bitmap(iw, ih, &pbgra));
                icons.insert(key, bmp);
                changed = true;
            }
        }
    });
    changed
}

fn refresh_results() {
    let mut s = pstate().lock().unwrap();
    let q = s.query.trim().to_string();
    if q.is_empty() {
        s.items.clear();
    } else if s.browser_mode && !s.active_browser.is_empty() {
        let is_url = smart_search::is_explicit_web_query(&q);
        s.items = vec![SmartItem {
            name: if is_url { format!("Open {q}") } else { format!("Search \"{q}\"") },
            subtitle: format!("in {}", smart_search::browser_label(&s.active_browser)),
            target: smart_search::resolve_web_url(&q),
            kind: SmartKind::Web,
        }];
    } else {
        s.items = smart_search::search_sync(&q, MAX_ROWS);
    }
    s.sel = 0;
    s.hover = None;
}

fn paste_clipboard(hwnd: HWND) {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        let h = GetClipboardData(13);
        if !h.is_null() {
            let ptr = GlobalLock(h) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 200 {
                    len += 1;
                }
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                pstate().lock().unwrap().query.push_str(clean.trim());
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
    }
    refresh_results();
}

pub(super) unsafe fn create_popup_hwnd(cls_name: &str, px: i32, py: i32, pw: i32, ph: i32) -> HWND {
    let cls: Vec<u16> = format!("{cls_name}\0").encode_utf16().collect();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(pop_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: std::ptr::null_mut(),
        hIcon: std::ptr::null_mut(),
        hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    RegisterClassExW(&wc);
    CreateWindowExW(
        WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        std::ptr::null(),
        WS_POPUP,
        px,
        py,
        pw,
        ph,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null(),
    )
}

fn spawn_popup() {
    thread::spawn(|| unsafe {
        let (pw, ph, px, py) = {
            let s = pstate().lock().unwrap();
            let pw = (POP_W * s.scale).round().max(1.0) as i32;
            let ph = (INPUT_H * s.scale).round().max(1.0) as i32;
            let (px, py) = calc_pos(&s.edge, s.anchor_x, s.anchor_y, s.anchor_w, s.anchor_h, s.scale, pw, ph);
            (pw, ph, px, py)
        };
        let hwnd = create_popup_hwnd("NexusSmartSearchFlyoutV4", px, py, pw, ph);
        if hwnd.is_null() {
            return;
        }
        pstate().lock().unwrap().hwnd = hwnd as isize;
        redraw(hwnd);
        ShowWindow(hwnd, SW_SHOW);
        force_focus(hwnd);
        SetTimer(hwnd, TIMER_BLUR, 50, None);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        KillTimer(hwnd, TIMER_BLUR);
        POP_GFX.with(|c| {
            *c.borrow_mut() = None;
        });
        pstate().lock().unwrap().hwnd = 0;
    });
}

unsafe extern "system" fn pop_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            redraw(hwnd);
            ValidateRect(hwnd, std::ptr::null());
            0
        }
        WM_TIMER => {
            if wparam == TIMER_BLUR {
                let (verify, opened_at) = {
                    let s = pstate().lock().unwrap();
                    (s.verify_mode, s.opened_at)
                };
                if verify {
                    return 0;
                }
                let past_grace = opened_at
                    .map(|t0| t0.elapsed().as_millis() >= 200)
                    .unwrap_or(true);
                if !past_grace {
                    return 0;
                }
                let fg_lost = GetForegroundWindow() != hwnd;
                let clicked_outside = if (GetAsyncKeyState(VK_LBUTTON as i32) < 0)
                    || (GetAsyncKeyState(VK_RBUTTON as i32) < 0)
                {
                    let mut pt = POINT { x: 0, y: 0 };
                    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    if GetCursorPos(&mut pt) != 0 && GetWindowRect(hwnd, &mut rc) != 0 {
                        pt.x < rc.left || pt.x > rc.right || pt.y < rc.top || pt.y > rc.bottom
                    } else {
                        false
                    }
                } else {
                    false
                };
                if fg_lost || clicked_outside {
                    KillTimer(hwnd, TIMER_BLUR);
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32) {
                if !ch.is_control() {
                    {
                        let mut s = pstate().lock().unwrap();
                        s.show_browsers = false;
                        if s.query.len() < 120 {
                            s.query.push(ch);
                        }
                    }
                    refresh_results();
                    redraw(hwnd);
                }
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            if ctrl && vk == b'V' as u16 {
                pstate().lock().unwrap().show_browsers = false;
                paste_clipboard(hwnd);
                redraw(hwnd);
                return 0;
            }
            match vk {
                VK_ESCAPE => {
                    let close = {
                        let mut s = pstate().lock().unwrap();
                        if s.show_browsers {
                            s.show_browsers = false;
                            false
                        } else {
                            true
                        }
                    };
                    if close {
                        DestroyWindow(hwnd);
                    } else {
                        redraw(hwnd);
                    }
                }
                VK_BACK => {
                    pstate().lock().unwrap().query.pop();
                    refresh_results();
                    redraw(hwnd);
                }
                VK_DOWN => {
                    let mut s = pstate().lock().unwrap();
                    if !s.items.is_empty() {
                        s.sel = (s.sel + 1) % s.items.len().min(MAX_ROWS);
                    }
                    drop(s);
                    redraw(hwnd);
                }
                VK_UP => {
                    let mut s = pstate().lock().unwrap();
                    if !s.items.is_empty() {
                        let n = s.items.len().min(MAX_ROWS);
                        s.sel = if s.sel == 0 { n - 1 } else { s.sel - 1 };
                    }
                    drop(s);
                    redraw(hwnd);
                }
                VK_RETURN => submit_active_or_web(hwnd),
                _ => {}
            }
            0
        }
        WM_MOUSEMOVE => {
            let scale = pstate().lock().unwrap().scale;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / scale;
            let next_hov = if ly >= INPUT_H + 3.0 {
                let idx = ((ly - INPUT_H - 3.0) / ROW_H).floor() as usize;
                let s = pstate().lock().unwrap();
                let n = if s.show_browsers { s.browsers.len() } else { s.items.len() }.min(MAX_ROWS);
                if idx < n { Some(idx) } else { None }
            } else {
                None
            };
            let changed = {
                let mut s = pstate().lock().unwrap();
                let ch = s.hover != next_hov;
                s.hover = next_hov;
                if let Some(i) = next_hov {
                    if !s.show_browsers {
                        s.sel = i;
                    }
                }
                ch
            };
            if changed {
                redraw(hwnd);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let scale = pstate().lock().unwrap().scale;
            let lx = (lparam & 0xFFFF) as i16 as f32 / scale;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / scale;
            force_focus(hwnd);
            if ly < INPUT_H {
                if lx < ARROW_BTN_X {
                    let mut s = pstate().lock().unwrap();
                    s.browser_mode = !s.browser_mode;
                    s.show_browsers = false;
                    drop(s);
                    refresh_results();
                    redraw(hwnd);
                } else if lx <= CONTROLS_END_X {
                    let mut s = pstate().lock().unwrap();
                    s.show_browsers = !s.show_browsers;
                    s.hover = None;
                    drop(s);
                    redraw(hwnd);
                } else if lx >= POP_W - 26.0 {
                    submit_active_or_web(hwnd);
                } else {
                    pstate().lock().unwrap().show_browsers = false;
                    redraw(hwnd);
                }
            } else if ly >= INPUT_H + 3.0 {
                let idx = ((ly - INPUT_H - 3.0) / ROW_H).floor() as usize;
                let (is_br, picked_br, picked_it, bid, cb) = {
                    let mut s = pstate().lock().unwrap();
                    if s.show_browsers {
                        let br = s.browsers.get(idx).map(|(id, _, _, _)| id.clone());
                        if let Some(ref b) = br {
                            s.active_browser = b.clone();
                            s.browser_mode = true;
                        }
                        s.show_browsers = false;
                        (true, br, None, s.active_browser.clone(), s.on_browser_pick.clone())
                    } else {
                        (false, None, s.items.get(idx).cloned(), s.active_browser.clone(), None)
                    }
                };
                if is_br {
                    if let (Some(b), Some(f)) = (picked_br, cb) {
                        f(b);
                    }
                    refresh_results();
                    redraw(hwnd);
                } else if let Some(it) = picked_it {
                    smart_search::launch_item_in(&it, &bid);
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_KILLFOCUS => {
            if !pstate().lock().unwrap().verify_mode {
                KillTimer(hwnd, TIMER_BLUR);
                DestroyWindow(hwnd);
            }
            0
        }
        WM_APP_ICON_READY => {
            if drain_ready_icons() {
                redraw(hwnd);
            }
            0
        }
        WM_APP_CLOSE_NOW | WM_CLOSE => {
            KillTimer(hwnd, TIMER_BLUR);
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            if !pstate().lock().unwrap().verify_mode {
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
