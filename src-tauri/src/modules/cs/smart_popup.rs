// cs/smart_popup.rs — Compact side flyout Smart Search matching Inex Island Spotlight:
// - Opens in Smart Search mode by default (apps, folders, files, safe math)
// - Left browser icon toggles Browser Search mode ON/OFF (glows blue when armed)
// - Small ▾ chevron right beside the icon opens the installed-browser picker dropdown
// - Native 48x48 IShellItemImageFactory icons with true premultiplied alpha (zero black halos)
// - Reliable outside-click dismissal (TIMER_BLUR + WM_KILLFOCUS)

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, ValidateRect, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SetFocus, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LBUTTON,
    VK_RBUTTON, VK_RETURN, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowRect, GetWindowThreadProcessId, KillTimer,
    LoadCursorW, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
    SetTimer, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST,
    IDC_ARROW, MSG, PM_REMOVE, SWP_NOACTIVATE, SW_SHOW, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_KEYDOWN,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::modules::smart_search::{self, SmartItem, SmartKind};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::theme::{Rgba, Theme};

const POP_W: f32 = 256.0;
const INPUT_H: f32 = 34.0;
const ROW_H: f32 = 38.0;
const MAX_ROWS: usize = 6;
const ICON_BTN_X: f32 = 4.0;
const ICON_BTN_W: f32 = 24.0;
const ARROW_BTN_X: f32 = 28.0;
const ARROW_BTN_W: f32 = 14.0;
const CONTROLS_END_X: f32 = 44.0;
const TIMER_BLUR: usize = 1;

const WM_APP_CLOSE_NOW: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 11;

struct PopupState {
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

fn pstate() -> &'static Mutex<PopupState> {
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

type PopGfx = (D2d, i32, i32, HashMap<String, ID2D1Bitmap>);

thread_local! {
    static POP_GFX: std::cell::RefCell<Option<PopGfx>> =
        const { std::cell::RefCell::new(None) };
}

fn load_browsers() -> Vec<(String, String, String, String)> {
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

unsafe fn apply_popup_glass(hwnd: HWND, is_light: bool) {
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

    let t = if is_light { Theme::light() } else { Theme::dark() };
    let dark: i32 = if is_light { 0 } else { 1 };
    let round_pref: i32 = 2;
    let border_col: u32 = if is_light { 0x00C8_C8C8 } else { 0x0038_3838 };
    let _ = DwmSetWindowAttribute(hwnd as _, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const i32 as *const _, 4);
    let _ = DwmSetWindowAttribute(hwnd as _, 33, &round_pref as *const i32 as *const _, 4);
    let _ = DwmSetWindowAttribute(hwnd as _, 34, &border_col as *const u32 as *const _, 4);
    let hmod = LoadLibraryA(c"user32.dll".as_ptr().cast());
    if !hmod.is_null() {
        if let Some(pa) = GetProcAddress(hmod, c"SetWindowCompositionAttribute".as_ptr().cast()) {
            let set_wca: SetWcaFn = std::mem::transmute::<_, SetWcaFn>(pa);
            let mut pol = AccentPolicy {
                accent_state: 4,
                accent_flags: 0,
                gradient_color: t.swca_gradient_color(),
                animation_id: 0,
            };
            let mut data = WcaData {
                attrib: 19,
                pv_data: &mut pol as *mut _ as *mut c_void,
                cb_data: std::mem::size_of::<AccentPolicy>(),
            };
            let _ = set_wca(hwnd, &mut data);
        }
    }
}

fn popup_logical_height(show_browsers: bool, browser_count: usize, item_count: usize) -> f32 {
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
fn calc_pos(edge: &str, ax: i32, ay: i32, aw: i32, ah: i32, scale: f32, pw: i32, ph: i32) -> (i32, i32) {
    let gap = (14.0 * scale).round() as i32;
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

fn ensure_icon(
    icons: &mut HashMap<String, ID2D1Bitmap>,
    d2d: &D2d,
    key: &str,
    path: &str,
    kind: &SmartKind,
) {
    if !key.is_empty() && !icons.contains_key(key) && !path.is_empty() {
        if let Some((iw, ih, pbgra)) = smart_search::resolve_shell_icon_pbgra(path, kind) {
            if let Some(bmp) = d2d.create_pbgra_bitmap(iw, ih, &pbgra) {
                icons.insert(key.to_string(), bmp);
            }
        }
    }
}

unsafe fn redraw(hwnd: HWND) {
    let (edge, ax, ay, aw, ah, scale, is_light, active_browser, browser_mode, show_browsers, browsers, query, items, sel, hover) = {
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
                apply_popup_glass(hwnd, is_light);
                *opt = Some((d2d, pw, ph, HashMap::new()));
            }
        }
        let Some((d2d, lw, lh_i, icons)) = opt.as_mut() else {
            return;
        };
        if *lw != pw || *lh_i != ph {
            SetWindowPos(hwnd, std::ptr::null_mut(), px, py, pw, ph, SWP_NOACTIVATE);
            d2d.resize(pw as u32, ph as u32);
            *lw = pw;
            *lh_i = ph;
        }

        // Lazily extract crisp 48x48 native OS icons (browsers, apps, folders, files).
        for (bid, _, _, exe_path) in &browsers {
            ensure_icon(icons, d2d, &format!("br:{bid}"), exe_path, &SmartKind::App);
        }
        if !show_browsers {
            for it in items.iter().take(MAX_ROWS) {
                match it.kind {
                    SmartKind::Folder => ensure_icon(icons, d2d, "folder:default", &it.target, &it.kind),
                    SmartKind::App => ensure_icon(icons, d2d, &format!("it:{}", it.target), &it.target, &it.kind),
                    SmartKind::File => ensure_icon(icons, d2d, &format!("it:{}", it.target), &it.target, &it.kind),
                    _ => {}
                }
            }
        }

        let t = if is_light { Theme::light() } else { Theme::dark() };
        let blue = Rgba::rgb(56, 189, 248);
        d2d.set_scale(scale);
        let bg = if is_light { t.main_bg.with_alpha(0.95) } else { t.main_bg.with_alpha(0.88) };
        d2d.begin(bg);

        // 1. Left browser icon toggle button (glows sky-blue when Browser Search mode is armed!)
        if browser_mode {
            d2d.fill_rounded(ICON_BTN_X, 5.0, ICON_BTN_W, INPUT_H - 10.0, 5.0, blue.with_alpha(0.24));
            d2d.stroke_rounded(ICON_BTN_X, 5.0, ICON_BTN_W, INPUT_H - 10.0, 5.0, blue.with_alpha(0.85), 1.1);
        }
        if let Some(bmp) = icons.get(&format!("br:{active_browser}")) {
            d2d.draw_bitmap(bmp, ICON_BTN_X + 3.0, 8.0, 18.0, 18.0);
        } else {
            let bshort = smart_search::browser_short(&active_browser);
            let bcol = if browser_mode { blue } else { t.text_muted };
            d2d.draw_text(bshort, ICON_BTN_X, 5.0, ICON_BTN_W, INPUT_H - 10.0, 10.5, bcol, true, TextAlign::Center, true);
        }

        // 2. Small dropdown chevron ▾ right beside the browser icon
        let chev_col = if show_browsers { blue } else { t.text_dim };
        let ax_c = ARROW_BTN_X + ARROW_BTN_W * 0.5;
        let ay_c = INPUT_H * 0.5;
        d2d.stroke_polyline(&[(ax_c - 3.0, ay_c - 1.5), (ax_c, ay_c + 1.8), (ax_c + 3.0, ay_c - 1.5)], chev_col, 1.3);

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
            d2d.draw_line(8.0, INPUT_H, POP_W - 8.0, INPUT_H, t.divider, 1.0);
            for (i, (bid, blbl, bsh, _)) in browsers.iter().take(MAX_ROWS).enumerate() {
                let ry = INPUT_H + 3.0 + i as f32 * ROW_H;
                let is_cur = bid == &active_browser;
                if hover == Some(i) || is_cur {
                    d2d.fill_rounded(5.0, ry, POP_W - 10.0, ROW_H - 2.0, 4.0, t.ctrl_hover);
                }
                if let Some(bmp) = icons.get(&format!("br:{bid}")) {
                    d2d.draw_bitmap(bmp, 11.0, ry + 8.0, 20.0, 20.0);
                } else {
                    d2d.draw_text(bsh, 10.0, ry, 22.0, ROW_H - 2.0, 10.5, if is_cur { blue } else { t.text_muted }, true, TextAlign::Center, true);
                }
                d2d.draw_text(blbl, 39.0, ry, POP_W - 60.0, ROW_H - 2.0, 11.5, if is_cur { blue } else { t.text_bright }, is_cur, TextAlign::Left, true);
                if is_cur {
                    d2d.draw_text("✓", POP_W - 24.0, ry, 16.0, ROW_H - 2.0, 10.8, blue, true, TextAlign::Center, true);
                }
            }
        } else if !items.is_empty() {
            d2d.draw_line(8.0, INPUT_H, POP_W - 8.0, INPUT_H, t.divider, 1.0);
            for (i, it) in items.iter().take(MAX_ROWS).enumerate() {
                let ry = INPUT_H + 3.0 + i as f32 * ROW_H;
                if hover == Some(i) || sel == i {
                    d2d.fill_rounded(5.0, ry, POP_W - 10.0, ROW_H - 2.0, 4.0, t.ctrl_hover);
                }
                // Real native Windows icon for folders, apps, and files (zero ugly [DIR]/[APP] text boxes!)
                let icon_opt = match it.kind {
                    SmartKind::Folder => icons.get("folder:default"),
                    SmartKind::App | SmartKind::File => icons.get(&format!("it:{}", it.target)),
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

unsafe fn create_popup_hwnd(cls_name: &str, px: i32, py: i32, pw: i32, ph: i32) -> HWND {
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
    let lines = GetDIBits(mem, bmp, 0, h as u32, pixels.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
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

        // 1. Default Smart Search bar
        redraw(hwnd);
        pump();
        std::thread::sleep(std::time::Duration::from_millis(90));
        redraw(hwnd);
        let _ = capture_hwnd_png(hwnd, &out_dir.join("10_popup_smart.png"));

        // 2. Installed-browsers dropdown (verify crisp transparent real icons!)
        {
            let mut s = pstate().lock().unwrap();
            s.show_browsers = true;
            s.hover = Some(0);
        }
        redraw(hwnd);
        pump();
        std::thread::sleep(std::time::Duration::from_millis(90));
        redraw(hwnd);
        let _ = capture_hwnd_png(hwnd, &out_dir.join("11_popup_browsers.png"));

        // 3. Local Smart Search results for "projects" (verify real Windows folder/app/file icons!)
        {
            let mut s = pstate().lock().unwrap();
            s.show_browsers = false;
            s.query = "projects".to_string();
            s.items = sample_items;
            s.hover = Some(0);
        }
        redraw(hwnd);
        pump();
        std::thread::sleep(std::time::Duration::from_millis(90));
        redraw(hwnd);
        let _ = capture_hwnd_png(hwnd, &out_dir.join("12_popup_results.png"));

        DestroyWindow(hwnd);
        POP_GFX.with(|c| {
            *c.borrow_mut() = None;
        });
        pstate().lock().unwrap().verify_mode = false;
    }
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
