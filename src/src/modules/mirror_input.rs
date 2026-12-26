//! Screen Mirror Win32 window state, touch/mouse/keyboard forwarding, and wnd_proc.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

use nexus_mirror_engine::protocol::constants::*;
use nexus_mirror_engine::protocol::control::{ControlMessage, Position};
use windows::Win32::Foundation::RECT;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT as SYS_POINT, RECT as SYS_RECT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_F1, VK_F11, VK_F12, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, GetWindowPlacement,
    GetWindowRect, IsZoomed, PostQuitMessage, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos,
    GWLP_USERDATA, GWL_STYLE, HWND_TOP, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, WHEEL_DELTA, WINDOWPLACEMENT, WM_APP, WM_CHAR, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SIZE, WM_SYSKEYDOWN, WM_SYSKEYUP, WS_EX_APPWINDOW, WS_POPUP, WS_VISIBLE,
};

use super::renderer::{
    compute_letterbox_rect, compute_window_rect_for_video, monitor_full_rect_for_window,
    monitor_work_rect_for_window, D3d11MirrorRenderer,
};
use crate::modules::mirror_decoder::DecodedVideoFrame;

pub(super) const WM_APP_NEW_FRAME: u32 = WM_APP + 1;
pub(super) const WM_APP_STOP: u32 = WM_APP + 2;

const AMOTION_EVENT_BUTTON_PRIMARY: u32 = 1 << 0;
const AMOTION_EVENT_BUTTON_SECONDARY: u32 = 1 << 1;
const AMOTION_EVENT_BUTTON_TERTIARY: u32 = 1 << 2;

const AMETA_ALT_ON: u32 = 0x02;
const AMETA_SHIFT_ON: u32 = 0x01;
const AMETA_CTRL_ON: u32 = 0x1000;

const AKEYCODE_HOME: u32 = 3;
const AKEYCODE_BACK: u32 = 4;
const AKEYCODE_0: u32 = 7;
const AKEYCODE_A: u32 = 29;
const AKEYCODE_DPAD_UP: u32 = 19;
const AKEYCODE_DPAD_DOWN: u32 = 20;
const AKEYCODE_DPAD_LEFT: u32 = 21;
const AKEYCODE_DPAD_RIGHT: u32 = 22;
const AKEYCODE_VOLUME_UP: u32 = 24;
const AKEYCODE_VOLUME_DOWN: u32 = 25;
const AKEYCODE_POWER: u32 = 26;
const AKEYCODE_TAB: u32 = 61;
const AKEYCODE_SPACE: u32 = 62;
const AKEYCODE_ENTER: u32 = 66;
const AKEYCODE_DEL: u32 = 67;
const AKEYCODE_GRAVE: u32 = 68;
const AKEYCODE_MINUS: u32 = 69;
const AKEYCODE_EQUALS: u32 = 70;
const AKEYCODE_LEFT_BRACKET: u32 = 71;
const AKEYCODE_RIGHT_BRACKET: u32 = 72;
const AKEYCODE_BACKSLASH: u32 = 73;
const AKEYCODE_SEMICOLON: u32 = 74;
const AKEYCODE_APOSTROPHE: u32 = 75;
const AKEYCODE_SLASH: u32 = 76;
const AKEYCODE_PAGE_UP: u32 = 92;
const AKEYCODE_PAGE_DOWN: u32 = 93;
const AKEYCODE_ESCAPE: u32 = 111;
const AKEYCODE_FORWARD_DEL: u32 = 112;
const AKEYCODE_MOVE_HOME: u32 = 122;
const AKEYCODE_MOVE_END: u32 = 123;
const AKEYCODE_F1: u32 = 131;
const AKEYCODE_APP_SWITCH: u32 = 187;

const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOSIZE: u32 = 0x0001;

pub(super) struct MirrorWindowState {
    pub hwnd: windows_sys::Win32::Foundation::HWND,
    pub renderer: D3d11MirrorRenderer,
    pub latest_frame: Arc<Mutex<Option<DecodedVideoFrame>>>,
    pub stop_flag: Arc<AtomicBool>,
    pub running: Arc<AtomicBool>,
    pub screen_off: Arc<AtomicBool>,
    pub ctrl_tx: mpsc::Sender<ControlMessage>,
    pub video_w: u32,
    pub video_h: u32,
    pub client_w: u32,
    pub client_h: u32,
    pub dest_rect: RECT,
    pub left_down: bool,
    pub mouse_buttons: u32,
    pub is_fullscreen: bool,
    pub saved_style: u32,
    pub saved_placement: WINDOWPLACEMENT,
}

impl MirrorWindowState {
    fn update_dest_rect(&mut self) {
        self.dest_rect = compute_letterbox_rect(self.video_w, self.video_h, self.client_w, self.client_h);
    }

    fn handle_new_frame(&mut self) {
        let frame = {
            let Ok(mut g) = self.latest_frame.lock() else {
                return;
            };
            g.take()
        };
        let Some(frame) = frame else {
            return;
        };

        if frame.width != self.video_w || frame.height != self.video_h {
            self.video_w = frame.width;
            self.video_h = frame.height;
            self.resize_for_orientation(frame.width, frame.height);
        }
        self.update_dest_rect();
        if let Err(e) = self.renderer.render_nv12(&frame, self.dest_rect, self.client_w, self.client_h) {
            eprintln!("[nexus-mirror] D3D11 present warn: {e}");
        }
    }

    fn resize_for_orientation(&mut self, new_w: u32, new_h: u32) {
        if self.is_fullscreen || unsafe { IsZoomed(self.hwnd) } != 0 {
            self.update_dest_rect();
            return;
        }
        let mut cur_rect: SYS_RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(self.hwnd, &mut cur_rect) };
        let cur_center = (
            (cur_rect.left + cur_rect.right) / 2,
            (cur_rect.top + cur_rect.bottom) / 2,
        );
        let work = monitor_work_rect_for_window(self.hwnd);
        let style = unsafe { GetWindowLongPtrW(self.hwnd, GWL_STYLE) } as u32;
        let (x, y, w, h) =
            compute_window_rect_for_video(new_w, new_h, work, Some(cur_center), style, WS_EX_APPWINDOW);
        unsafe {
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let mut client: SYS_RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut client) };
        self.client_w = (client.right - client.left).max(1) as u32;
        self.client_h = (client.bottom - client.top).max(1) as u32;
        let _ = self.renderer.resize(self.client_w, self.client_h);
        self.update_dest_rect();
    }

    fn toggle_fullscreen(&mut self) {
        unsafe {
            if !self.is_fullscreen {
                self.saved_style = GetWindowLongPtrW(self.hwnd, GWL_STYLE) as u32;
                self.saved_placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
                GetWindowPlacement(self.hwnd, &mut self.saved_placement);
                let mon = monitor_full_rect_for_window(self.hwnd);
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE) as isize);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOP,
                    mon.left,
                    mon.top,
                    mon.right - mon.left,
                    mon.bottom - mon.top,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
                self.is_fullscreen = true;
            } else {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, self.saved_style as isize);
                SetWindowPlacement(self.hwnd, &self.saved_placement);
                SetWindowPos(
                    self.hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
                self.is_fullscreen = false;
            }
        }
    }

    fn map_client_to_phone(&self, x: i32, y: i32) -> Position {
        let dw = (self.dest_rect.right - self.dest_rect.left).max(1);
        let dh = (self.dest_rect.bottom - self.dest_rect.top).max(1);
        let cx = x.clamp(self.dest_rect.left, self.dest_rect.right - 1) - self.dest_rect.left;
        let cy = y.clamp(self.dest_rect.top, self.dest_rect.bottom - 1) - self.dest_rect.top;
        let px = ((cx as i64 * self.video_w as i64) / dw as i64)
            .clamp(0, (self.video_w as i64 - 1).max(0)) as i32;
        let py = ((cy as i64 * self.video_h as i64) / dh as i64)
            .clamp(0, (self.video_h as i64 - 1).max(0)) as i32;
        Position {
            x: px,
            y: py,
            screen_width: self.video_w.min(u16::MAX as u32) as u16,
            screen_height: self.video_h.min(u16::MAX as u32) as u16,
        }
    }

    fn send_touch(&self, action: u8, x: i32, y: i32, pressure: f32, action_button: u32) {
        let position = self.map_client_to_phone(x, y);
        let _ = self.ctrl_tx.try_send(ControlMessage::InjectTouchEvent {
            action,
            pointer_id: POINTER_ID_MOUSE,
            position,
            pressure,
            action_button,
            buttons: self.mouse_buttons,
        });
    }
}

pub(super) unsafe extern "system" fn mirror_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MirrorWindowState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_APP_NEW_FRAME => {
            state.handle_new_frame();
            0
        }
        WM_APP_STOP => {
            DestroyWindow(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => DefWindowProcW(hwnd, msg, wparam, lparam),
        WM_SIZE => {
            let cw = (lparam & 0xffff) as u32;
            let ch = ((lparam >> 16) & 0xffff) as u32;
            if cw > 0 && ch > 0 {
                state.client_w = cw;
                state.client_h = ch;
                let _ = state.renderer.resize(cw, ch);
                state.update_dest_rect();
                if let Err(e) = state.renderer.redraw_last(state.dest_rect, cw, ch) {
                    eprintln!("[nexus-mirror] Resize redraw warn: {e}");
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            state.left_down = true;
            state.mouse_buttons |= AMOTION_EVENT_BUTTON_PRIMARY;
            let (x, y) = lp_coords(lparam);
            state.send_touch(AMOTION_EVENT_ACTION_DOWN, x, y, 1.0, AMOTION_EVENT_BUTTON_PRIMARY);
            0
        }
        WM_MOUSEMOVE => {
            if state.left_down {
                let (x, y) = lp_coords(lparam);
                state.send_touch(AMOTION_EVENT_ACTION_MOVE, x, y, 1.0, 0);
            }
            0
        }
        WM_LBUTTONUP => {
            if state.left_down {
                state.left_down = false;
                state.mouse_buttons &= !AMOTION_EVENT_BUTTON_PRIMARY;
                let (x, y) = lp_coords(lparam);
                state.send_touch(AMOTION_EVENT_ACTION_UP, x, y, 0.0, AMOTION_EVENT_BUTTON_PRIMARY);
                ReleaseCapture();
            }
            0
        }
        WM_RBUTTONDOWN => {
            state.mouse_buttons |= AMOTION_EVENT_BUTTON_SECONDARY;
            let _ = state.ctrl_tx.try_send(ControlMessage::BackOrScreenOn { action: AKEY_EVENT_ACTION_DOWN });
            0
        }
        WM_RBUTTONUP => {
            state.mouse_buttons &= !AMOTION_EVENT_BUTTON_SECONDARY;
            let _ = state.ctrl_tx.try_send(ControlMessage::BackOrScreenOn { action: AKEY_EVENT_ACTION_UP });
            0
        }
        WM_MBUTTONDOWN => {
            state.mouse_buttons |= AMOTION_EVENT_BUTTON_TERTIARY;
            let _ = state.ctrl_tx.try_send(ControlMessage::InjectKeycode {
                action: AKEY_EVENT_ACTION_DOWN,
                keycode: AKEYCODE_HOME,
                repeat: 0,
                metastate: 0,
            });
            0
        }
        WM_MBUTTONUP => {
            state.mouse_buttons &= !AMOTION_EVENT_BUTTON_TERTIARY;
            let _ = state.ctrl_tx.try_send(ControlMessage::InjectKeycode {
                action: AKEY_EVENT_ACTION_UP,
                keycode: AKEYCODE_HOME,
                repeat: 0,
                metastate: 0,
            });
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as u16) as i16 as f32 / WHEEL_DELTA as f32;
            let mut pt = SYS_POINT {
                x: ((lparam & 0xffff) as u16) as i16 as i32,
                y: (((lparam >> 16) & 0xffff) as u16) as i16 as i32,
            };
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
            let _ = state.ctrl_tx.try_send(ControlMessage::InjectScrollEvent {
                position: state.map_client_to_phone(pt.x, pt.y),
                hscroll: 0.0,
                vscroll: delta.clamp(-16.0, 16.0),
                buttons: state.mouse_buttons,
            });
            0
        }
        WM_MOUSEHWHEEL => {
            let delta = ((wparam >> 16) as u16) as i16 as f32 / WHEEL_DELTA as f32;
            let mut pt = SYS_POINT {
                x: ((lparam & 0xffff) as u16) as i16 as i32,
                y: (((lparam >> 16) & 0xffff) as u16) as i16 as i32,
            };
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
            let _ = state.ctrl_tx.try_send(ControlMessage::InjectScrollEvent {
                position: state.map_client_to_phone(pt.x, pt.y),
                hscroll: (-delta).clamp(-16.0, 16.0),
                vscroll: 0.0,
                buttons: state.mouse_buttons,
            });
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam as u16;
            let is_repeat = (lparam & (1 << 30)) != 0;
            let alt = (GetKeyState(VK_MENU as i32) & -0x8000i16) != 0;
            let shift = (GetKeyState(VK_SHIFT as i32) & -0x8000i16) != 0;
            let ctrl = (GetKeyState(VK_CONTROL as i32) & -0x8000i16) != 0;

            if !is_repeat && (vk == VK_F11 || (alt && vk == b'F' as u16)) {
                state.toggle_fullscreen();
                return 0;
            }
            if !is_repeat && alt && !ctrl {
                match vk {
                    k if k == b'O' as u16 => {
                        let on = shift;
                        state.screen_off.store(!on, Ordering::Relaxed);
                        let _ = state.ctrl_tx.try_send(ControlMessage::SetDisplayPower { on });
                        return 0;
                    }
                    k if k == b'R' as u16 => {
                        let _ = state.ctrl_tx.try_send(ControlMessage::RotateDevice);
                        return 0;
                    }
                    k if k == b'H' as u16 => { send_click_keycode(&state.ctrl_tx, AKEYCODE_HOME); return 0; }
                    k if k == b'B' as u16 => { send_click_keycode(&state.ctrl_tx, AKEYCODE_BACK); return 0; }
                    k if k == b'S' as u16 => { send_click_keycode(&state.ctrl_tx, AKEYCODE_APP_SWITCH); return 0; }
                    k if k == b'P' as u16 => { send_click_keycode(&state.ctrl_tx, AKEYCODE_POWER); return 0; }
                    k if k == b'N' as u16 => {
                        let msg = if shift { ControlMessage::CollapsePanels } else { ControlMessage::ExpandNotificationPanel };
                        let _ = state.ctrl_tx.try_send(msg);
                        return 0;
                    }
                    _ => {}
                }
            }

            if let Some(keycode) = map_vk_to_android(vk, ctrl) {
                let meta = build_android_meta(shift, ctrl, alt);
                let _ = state.ctrl_tx.try_send(ControlMessage::InjectKeycode {
                    action: AKEY_EVENT_ACTION_DOWN,
                    keycode,
                    repeat: u32::from(is_repeat),
                    metastate: meta,
                });
            }
            0
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let vk = wparam as u16;
            let alt = (GetKeyState(VK_MENU as i32) & -0x8000i16) != 0;
            let shift = (GetKeyState(VK_SHIFT as i32) & -0x8000i16) != 0;
            let ctrl = (GetKeyState(VK_CONTROL as i32) & -0x8000i16) != 0;
            if let Some(keycode) = map_vk_to_android(vk, ctrl) {
                let meta = build_android_meta(shift, ctrl, alt);
                let _ = state.ctrl_tx.try_send(ControlMessage::InjectKeycode {
                    action: AKEY_EVENT_ACTION_UP,
                    keycode,
                    repeat: 0,
                    metastate: meta,
                });
            }
            0
        }
        WM_CHAR => {
            let code = wparam as u32;
            let ctrl = (GetKeyState(VK_CONTROL as i32) & -0x8000i16) != 0;
            let alt = (GetKeyState(VK_MENU as i32) & -0x8000i16) != 0;
            if !ctrl && !alt && code >= 0x20 {
                if let Some(ch) = char::from_u32(code) {
                    let _ = state.ctrl_tx.try_send(ControlMessage::InjectText { text: ch.to_string() });
                }
            }
            0
        }
        WM_CLOSE => {
            if state.screen_off.swap(false, Ordering::SeqCst) {
                let _ = state.ctrl_tx.try_send(ControlMessage::SetDisplayPower { on: true });
            }
            state.stop_flag.store(true, Ordering::SeqCst);
            state.running.store(false, Ordering::SeqCst);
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

fn send_click_keycode(tx: &mpsc::Sender<ControlMessage>, keycode: u32) {
    let _ = tx.try_send(ControlMessage::InjectKeycode { action: AKEY_EVENT_ACTION_DOWN, keycode, repeat: 0, metastate: 0 });
    let _ = tx.try_send(ControlMessage::InjectKeycode { action: AKEY_EVENT_ACTION_UP, keycode, repeat: 0, metastate: 0 });
}

fn lp_coords(lparam: LPARAM) -> (i32, i32) {
    (((lparam & 0xffff) as u16) as i16 as i32, (((lparam >> 16) & 0xffff) as u16) as i16 as i32)
}

fn build_android_meta(shift: bool, ctrl: bool, alt: bool) -> u32 {
    let mut m = 0u32;
    if shift { m |= AMETA_SHIFT_ON; }
    if ctrl { m |= AMETA_CTRL_ON; }
    if alt { m |= AMETA_ALT_ON; }
    m
}

fn map_vk_to_android(vk: u16, ctrl: bool) -> Option<u32> {
    match vk {
        VK_BACK => Some(AKEYCODE_DEL),
        VK_TAB => Some(AKEYCODE_TAB),
        VK_RETURN => Some(AKEYCODE_ENTER),
        VK_ESCAPE => Some(AKEYCODE_ESCAPE),
        VK_SPACE if ctrl => Some(AKEYCODE_SPACE),
        VK_PRIOR => Some(AKEYCODE_PAGE_UP),
        VK_NEXT => Some(AKEYCODE_PAGE_DOWN),
        VK_END => Some(AKEYCODE_MOVE_END),
        VK_HOME => Some(AKEYCODE_MOVE_HOME),
        VK_LEFT => Some(AKEYCODE_DPAD_LEFT),
        VK_UP => Some(AKEYCODE_DPAD_UP),
        VK_RIGHT => Some(AKEYCODE_DPAD_RIGHT),
        VK_DOWN => Some(AKEYCODE_DPAD_DOWN),
        VK_DELETE => Some(AKEYCODE_FORWARD_DEL),
        v if ctrl && (b'A' as u16..=b'Z' as u16).contains(&v) => Some(AKEYCODE_A + (v - b'A' as u16) as u32),
        v if ctrl && (b'0' as u16..=b'9' as u16).contains(&v) => Some(AKEYCODE_0 + (v - b'0' as u16) as u32),
        v if (VK_F1..=VK_F12).contains(&v) => Some(AKEYCODE_F1 + (v - VK_F1) as u32),
        0xAF => Some(AKEYCODE_VOLUME_UP),
        0xAE => Some(AKEYCODE_VOLUME_DOWN),
        0xBA if ctrl => Some(AKEYCODE_SEMICOLON),
        0xBB if ctrl => Some(AKEYCODE_EQUALS),
        0xBD if ctrl => Some(AKEYCODE_MINUS),
        0xBF if ctrl => Some(AKEYCODE_SLASH),
        0xC0 if ctrl => Some(AKEYCODE_GRAVE),
        0xDB if ctrl => Some(AKEYCODE_LEFT_BRACKET),
        0xDC if ctrl => Some(AKEYCODE_BACKSLASH),
        0xDD if ctrl => Some(AKEYCODE_RIGHT_BRACKET),
        0xDE if ctrl => Some(AKEYCODE_APOSTROPHE),
        _ => None,
    }
}
