//! Native Win32 + Direct2D fullscreen Circle to Search overlay (zero WebView2).
//! Rendering lives in `overlay_render.rs`.

#[path = "overlay_render.rs"]
mod overlay_render;

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_ESCAPE,
};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_ARROW, IDC_CROSS, IDC_HAND, MSG, SW_SHOW, WM_APP,
    WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::{
    capture::FrozenFrame, copy_circle_text, lens, music, process_circle_selection,
    search_circle_text, translate_selection, TranslatedLine,
};
use crate::ui::commands_data::lang_label;
use crate::ui::d2d::D2d;

const WM_APP_OVERLAY_RESULT: u32 = WM_APP + 51;
const WM_APP_OVERLAY_CLOSE: u32 = WM_APP + 52;
const TOAST_TIMER_ID: usize = 7;

static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
static OVERLAY_OPEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Ask,
    Lasso,
    Translate,
    Ocr,
}

#[derive(Clone)]
enum Hit {
    RailGrip,
    ToolLasso,
    ToolTranslate,
    ToolMusic,
    ToolOcr,
    Close,
    LangToggle,
    LangSelect(&'static str),
    GTranslateWeb,
    AskLens,
    AskOcr,
    AskTranslate,
    AskGTranslate,
    AskRedraw,
    OcrCopy,
    OcrSearch,
    OcrRedraw,
}

enum AsyncResult {
    Ocr { text: String, error: Option<String> },
    Translation {
        lines: Vec<TranslatedLine>,
        error: Option<String>,
    },
    StatusError(String),
}

fn result_queue() -> &'static Mutex<Vec<AsyncResult>> {
    static Q: OnceLock<Mutex<Vec<AsyncResult>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

fn post_result(hwnd: isize, res: AsyncResult) {
    if OVERLAY_HWND.load(Ordering::SeqCst) != hwnd || hwnd == 0 {
        return;
    }
    result_queue()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(res);
    unsafe {
        let _ = PostMessageW(hwnd as _, WM_APP_OVERLAY_RESULT, 0, 0);
    }
}

pub fn is_open() -> bool {
    OVERLAY_OPEN.load(Ordering::SeqCst) && OVERLAY_HWND.load(Ordering::SeqCst) != 0
}

pub fn focus_existing() {
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        unsafe {
            ShowWindow(hwnd as _, SW_SHOW);
            SetForegroundWindow(hwnd as _);
        }
    }
}

pub fn close_overlay() {
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(hwnd as _, WM_APP_OVERLAY_CLOSE, 0, 0);
        }
    }
}

struct OverlayState {
    hwnd: isize,
    d2d: D2d,
    bg_bmp: Option<ID2D1Bitmap>,
    phys_w: u32,
    phys_h: u32,
    scale: f32,
    win_w: f32,
    win_h: f32,
    tool: Tool,
    target_lang: String,
    lang_menu_open: bool,
    translate_mode: String,
    rail_x: f32,
    rail_y: f32,
    dragging_rail: bool,
    rail_drag_dx: f32,
    rail_drag_dy: f32,
    drawing: bool,
    points: Vec<(f32, f32)>,
    sel_box: Option<Rect>,
    show_ask: bool,
    show_ocr_card: bool,
    ocr_text: String,
    ocr_busy: bool,
    tr_lines: Vec<TranslatedLine>,
    tr_busy: bool,
    status_chip: Option<String>,
    toast: Option<String>,
    mx: f32,
    my: f32,
    hits: Vec<(Rect, Hit)>,
    on_closed: Arc<dyn Fn() + Send + Sync>,
}

impl OverlayState {
    fn phys_box(&self, box_r: Option<Rect>) -> (u32, u32, u32, u32) {
        match box_r {
            Some(r) => {
                let x = (r.x * self.scale).round().max(0.0) as u32;
                let y = (r.y * self.scale).round().max(0.0) as u32;
                let w = (r.w * self.scale).round().max(4.0) as u32;
                let h = (r.h * self.scale).round().max(4.0) as u32;
                (
                    x.min(self.phys_w.saturating_sub(1)),
                    y.min(self.phys_h.saturating_sub(1)),
                    w,
                    h,
                )
            }
            None => (0, 0, 0, 0),
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(msg.into());
        unsafe {
            let _ = SetTimer(self.hwnd as _, TOAST_TIMER_ID, 1800, None);
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd as _, std::ptr::null(), 0);
        }
    }

    fn reset_selection(&mut self) {
        self.points.clear();
        self.sel_box = None;
        self.show_ask = false;
        self.show_ocr_card = false;
        self.lang_menu_open = false;
        self.ocr_text.clear();
        self.ocr_busy = false;
        if self.tool != Tool::Translate {
            self.tr_lines.clear();
            self.tr_busy = false;
        }
        self.status_chip = None;
    }

    fn run_ocr(&mut self, rect: Rect) {
        self.tr_lines.clear();
        self.show_ask = false;
        self.show_ocr_card = true;
        self.ocr_busy = true;
        self.ocr_text = "Extracting text offline...".to_string();
        let (x, y, w, h) = self.phys_box(Some(rect));
        let hwnd = self.hwnd;
        crate::runtime::spawn(async move {
            match process_circle_selection(x, y, w, h, "ocr".to_string()).await {
                Ok(res) => post_result(
                    hwnd,
                    AsyncResult::Ocr {
                        text: res.text,
                        error: res.error,
                    },
                ),
                Err(e) => post_result(
                    hwnd,
                    AsyncResult::Ocr {
                        text: String::new(),
                        error: Some(e),
                    },
                ),
            }
        });
    }

    fn run_translate(&mut self, rect: Option<Rect>) {
        if self.translate_mode == "google_web" {
            self.launch_gtranslate_web(rect);
            return;
        }
        self.show_ask = false;
        self.show_ocr_card = false;
        self.tr_busy = true;
        self.status_chip = Some(format!("Translating to {}...", lang_label(&self.target_lang)));
        let (x, y, w, h) = self.phys_box(rect);
        let tl = self.target_lang.clone();
        let hwnd = self.hwnd;
        crate::runtime::spawn(async move {
            match translate_selection(x, y, w, h, tl).await {
                Ok(res) => {
                    if res.ok {
                        post_result(
                            hwnd,
                            AsyncResult::Translation {
                                lines: res.lines,
                                error: None,
                            },
                        );
                    } else {
                        post_result(
                            hwnd,
                            AsyncResult::Translation {
                                lines: Vec::new(),
                                error: res.error,
                            },
                        );
                    }
                }
                Err(e) => post_result(
                    hwnd,
                    AsyncResult::Translation {
                        lines: Vec::new(),
                        error: Some(e),
                    },
                ),
            }
        });
    }

    fn launch_lens(&mut self, rect: Rect) {
        let (x, y, w, h) = self.phys_box(Some(rect));
        let hwnd = self.hwnd;
        self.status_chip = Some("Opening Google Lens...".to_string());
        crate::runtime::spawn(async move {
            if let Err(e) = lens::run_lens_search_impl(x, y, w, h).await {
                post_result(hwnd, AsyncResult::StatusError(format!("Lens failed: {e}")));
            }
        });
    }

    fn launch_gtranslate_web(&mut self, rect: Option<Rect>) {
        let (x, y, w, h) = self.phys_box(rect);
        let tl = self.target_lang.clone();
        let hwnd = self.hwnd;
        self.status_chip = Some("Opening Google Translate...".to_string());
        crate::runtime::spawn(async move {
            if let Err(e) = lens::google_translate_image_impl(x, y, w, h, tl).await {
                post_result(
                    hwnd,
                    AsyncResult::StatusError(format!("Translate web failed: {e}")),
                );
            }
        });
    }

    fn launch_music(&mut self) {
        let hwnd = self.hwnd;
        self.status_chip = Some("Listening to PC audio...".to_string());
        crate::runtime::spawn(async move {
            if let Err(e) = music::recognize_desktop_music_impl().await {
                post_result(hwnd, AsyncResult::StatusError(format!("Audio error: {e}")));
            }
        });
    }

    fn handle_hit(&mut self, hit: Hit) {
        match hit {
            Hit::RailGrip => {
                self.dragging_rail = true;
                self.rail_drag_dx = self.mx - self.rail_x;
                self.rail_drag_dy = self.my - self.rail_y;
            }
            Hit::ToolLasso => {
                self.tool = Tool::Lasso;
                self.show_ask = false;
                self.show_ocr_card = false;
                self.lang_menu_open = false;
                self.tr_lines.clear();
            }
            Hit::ToolTranslate => {
                self.tool = Tool::Translate;
                self.show_ask = false;
                self.show_ocr_card = false;
                self.lang_menu_open = false;
                self.sel_box = None;
                self.run_translate(None);
            }
            Hit::ToolMusic => {
                self.lang_menu_open = false;
                self.launch_music();
            }
            Hit::ToolOcr => {
                self.tool = Tool::Ocr;
                self.show_ask = false;
                self.lang_menu_open = false;
                self.tr_lines.clear();
            }
            Hit::Close => {
                self.lang_menu_open = false;
                close_overlay();
            }
            Hit::LangToggle => {
                self.lang_menu_open = !self.lang_menu_open;
            }
            Hit::LangSelect(code) => {
                self.lang_menu_open = false;
                let changed = self.target_lang != code;
                self.target_lang = code.to_string();
                if self.tool == Tool::Translate && (changed || self.tr_lines.is_empty()) {
                    self.run_translate(self.sel_box);
                }
            }
            Hit::GTranslateWeb | Hit::AskGTranslate => {
                self.launch_gtranslate_web(self.sel_box);
            }
            Hit::AskLens => {
                if let Some(b) = self.sel_box {
                    self.launch_lens(b);
                }
            }
            Hit::AskOcr => {
                if let Some(b) = self.sel_box {
                    self.run_ocr(b);
                }
            }
            Hit::AskTranslate => {
                if let Some(b) = self.sel_box {
                    self.tool = Tool::Translate;
                    self.run_translate(Some(b));
                }
            }
            Hit::AskRedraw | Hit::OcrRedraw => self.reset_selection(),
            Hit::OcrCopy => {
                if !self.ocr_text.trim().is_empty() && !self.ocr_busy {
                    copy_circle_text(self.ocr_text.clone());
                    self.show_toast("Copied to clipboard");
                }
            }
            Hit::OcrSearch => {
                if !self.ocr_text.trim().is_empty() && !self.ocr_busy {
                    let _ = search_circle_text(self.ocr_text.clone());
                }
            }
        }
        self.invalidate();
    }
}

pub fn spawn_overlay(
    frame: FrozenFrame,
    default_action: String,
    target_lang: String,
    translate_mode: String,
    on_closed: Arc<dyn Fn() + Send + Sync>,
) {
    if is_open() {
        focus_existing();
        return;
    }
    thread::Builder::new()
        .name("nexus-cs-overlay".to_string())
        .spawn(move || unsafe {
            run_overlay_thread(frame, default_action, target_lang, translate_mode, on_closed);
        })
        .ok();
}

unsafe fn run_overlay_thread(
    frame: FrozenFrame,
    default_action: String,
    target_lang: String,
    translate_mode: String,
    on_closed: Arc<dyn Fn() + Send + Sync>,
) {
    let class_name: Vec<u16> = "InexLinkCsOverlayD2D\0".encode_utf16().collect();
    let title: Vec<u16> = "Inex Link Circle to Search\0".encode_utf16().collect();
    let hinst = GetModuleHandleW(std::ptr::null());

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(overlay_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: std::ptr::null_mut(),
        hCursor: LoadCursorW(std::ptr::null_mut(), IDC_CROSS),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    let _ = RegisterClassExW(&wc);

    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class_name.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        frame.monitor_left,
        frame.monitor_top,
        frame.width as i32,
        frame.height as i32,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        hinst,
        std::ptr::null(),
    );
    if hwnd.is_null() {
        on_closed();
        return;
    }

    let scale = (frame.scale as f32).clamp(0.75, 3.0);
    let win_w = frame.width as f32 / scale;
    let win_h = frame.height as f32 / scale;
    let Ok(d2d) = D2d::new(hwnd as isize, frame.width, frame.height) else {
        DestroyWindow(hwnd);
        on_closed();
        return;
    };
    let bg_bmp = d2d.create_bgra_bitmap(frame.width, frame.height, &frame.bgra);

    let init_tool = match default_action.as_str() {
        "translate" => Tool::Translate,
        "ocr" => Tool::Ocr,
        "lens" => Tool::Lasso,
        _ => Tool::Ask,
    };

    let mut state = Box::new(OverlayState {
        hwnd: hwnd as isize,
        d2d,
        bg_bmp,
        phys_w: frame.width,
        phys_h: frame.height,
        scale,
        win_w,
        win_h,
        tool: init_tool,
        target_lang: if target_lang.trim().is_empty() {
            "bn".to_string()
        } else {
            target_lang
        },
        lang_menu_open: false,
        translate_mode,
        rail_x: (win_w - 62.0).max(12.0),
        rail_y: (win_h * 0.5 - 114.0).max(12.0),
        dragging_rail: false,
        rail_drag_dx: 0.0,
        rail_drag_dy: 0.0,
        drawing: false,
        points: Vec::new(),
        sel_box: None,
        show_ask: false,
        show_ocr_card: false,
        ocr_text: String::new(),
        ocr_busy: false,
        tr_lines: Vec::new(),
        tr_busy: false,
        status_chip: None,
        toast: None,
        mx: -1.0,
        my: -1.0,
        hits: Vec::new(),
        on_closed: on_closed.clone(),
    });

    if state.tool == Tool::Translate && state.translate_mode != "google_web" {
        state.run_translate(None);
    }

    OVERLAY_HWND.store(hwnd as isize, Ordering::SeqCst);
    OVERLAY_OPEN.store(true, Ordering::SeqCst);

    let ptr = Box::into_raw(state);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);

    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    OVERLAY_HWND.store(0, Ordering::SeqCst);
    OVERLAY_OPEN.store(false, Ordering::SeqCst);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    let dropped = Box::from_raw(ptr);
    (dropped.on_closed)();
    drop(dropped);
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
        as *mut OverlayState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_PAINT => {
            let mut rc = std::mem::zeroed();
            let _ = GetClientRect(hwnd, &mut rc);
            let pw = (rc.right - rc.left).max(1) as u32;
            let ph = (rc.bottom - rc.top).max(1) as u32;
            st.win_w = pw as f32 / st.scale;
            st.win_h = ph as f32 / st.scale;
            st.render();
            windows_sys::Win32::Graphics::Gdi::ValidateRect(hwnd, std::ptr::null());
            0
        }
        WM_SETCURSOR => {
            let over_ui = st.hits.iter().any(|(r, _)| r.contains(st.mx, st.my));
            let cur = if st.dragging_rail {
                IDC_ARROW
            } else if over_ui {
                IDC_HAND
            } else {
                IDC_CROSS
            };
            windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(LoadCursorW(
                std::ptr::null_mut(),
                cur,
            ));
            1
        }
        WM_KEYDOWN => {
            if wparam as u16 == VK_ESCAPE {
                if st.lang_menu_open {
                    st.lang_menu_open = false;
                    st.invalidate();
                    return 0;
                }
                DestroyWindow(hwnd);
                return 0;
            }
            0
        }
        WM_RBUTTONUP => {
            if st.sel_box.is_some() {
                st.reset_selection();
                st.invalidate();
            } else {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32 / st.scale;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.scale;
            st.mx = x;
            st.my = y;
            if let Some((_, hit)) = st.hits.iter().rev().find(|(r, _)| r.contains(x, y)).cloned() {
                if !matches!(hit, Hit::LangToggle | Hit::LangSelect(_)) {
                    st.lang_menu_open = false;
                }
                st.handle_hit(hit);
                if st.dragging_rail {
                    SetCapture(hwnd);
                }
                return 0;
            }
            if st.lang_menu_open {
                st.lang_menu_open = false;
                st.invalidate();
                return 0;
            }
            st.drawing = true;
            st.show_ask = false;
            st.show_ocr_card = false;
            st.points.clear();
            st.points.push((x, y));
            if st.tool != Tool::Translate {
                st.tr_lines.clear();
            }
            SetCapture(hwnd);
            st.invalidate();
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as f32 / st.scale;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.scale;
            st.mx = x;
            st.my = y;
            if st.dragging_rail {
                st.rail_x = x - st.rail_drag_dx;
                st.rail_y = y - st.rail_drag_dy;
                st.invalidate();
            } else if st.drawing {
                if st
                    .points
                    .last()
                    .map(|&(lx, ly)| (x - lx).hypot(y - ly) >= 3.0)
                    .unwrap_or(true)
                {
                    st.points.push((x, y));
                    st.invalidate();
                }
            } else {
                st.invalidate();
            }
            0
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if st.dragging_rail {
                st.dragging_rail = false;
                return 0;
            }
            if st.drawing {
                st.drawing = false;
                if st.points.len() >= 2 {
                    let (mut min_x, mut min_y) = st.points[0];
                    let (mut max_x, mut max_y) = st.points[0];
                    for &(px, py) in &st.points[1..] {
                        min_x = min_x.min(px);
                        min_y = min_y.min(py);
                        max_x = max_x.max(px);
                        max_y = max_y.max(py);
                    }
                    let bw = max_x - min_x;
                    let bh = max_y - min_y;
                    st.points.clear();
                    if bw >= 12.0 && bh >= 12.0 {
                        let r = Rect::new(min_x, min_y, bw, bh);
                        st.sel_box = Some(r);
                        match st.tool {
                            Tool::Ask => st.show_ask = true,
                            Tool::Ocr => st.run_ocr(r),
                            Tool::Translate => st.run_translate(Some(r)),
                            Tool::Lasso => st.launch_lens(r),
                        }
                    } else {
                        st.reset_selection();
                    }
                } else {
                    st.reset_selection();
                }
                st.invalidate();
            }
            0
        }
        WM_APP_OVERLAY_RESULT => {
            let drained: Vec<AsyncResult> = result_queue()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .drain(..)
                .collect();
            for res in drained {
                match res {
                    AsyncResult::Ocr { text, error } => {
                        st.ocr_busy = false;
                        st.ocr_text = error.unwrap_or(text);
                    }
                    AsyncResult::Translation { lines, error } => {
                        st.tr_busy = false;
                        st.status_chip = None;
                        if let Some(e) = error {
                            st.show_toast(e);
                        } else {
                            st.tr_lines = lines;
                            if st.tr_lines.is_empty() {
                                st.show_toast("No text detected to translate");
                            }
                        }
                    }
                    AsyncResult::StatusError(e) => {
                        st.status_chip = None;
                        st.show_toast(e);
                    }
                }
            }
            st.invalidate();
            0
        }
        WM_TIMER => {
            if wparam == TOAST_TIMER_ID {
                let _ = KillTimer(hwnd, TOAST_TIMER_ID);
                st.toast = None;
                st.invalidate();
            }
            0
        }
        WM_APP_OVERLAY_CLOSE | WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            OVERLAY_HWND.store(0, Ordering::SeqCst);
            OVERLAY_OPEN.store(false, Ordering::SeqCst);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
