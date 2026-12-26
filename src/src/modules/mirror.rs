//! Pure-Rust Native Win32 + Direct3D 11 Screen Mirror Window (`Inex Link`).
//! Coordinates Media Foundation decoding (`mirror_decoder.rs`), D3D11 NV12 presentation
//! (`mirror_renderer.rs`), Win32 input forwarding (`mirror_input.rs`), and WASAPI audio (`mirror_audio.rs`).

#[path = "mirror_input.rs"]
mod input;
#[path = "mirror_renderer.rs"]
mod renderer;

use crate::modules::mirror_audio::{start_pcm_player, start_raw_player, NativeAudioPlayer};
use crate::modules::mirror_decoder::{
    AudioCodecKind, AudioMfDecoder, DecodedVideoFrame, H264MfDecoder, MfSession,
};
use input::{mirror_wnd_proc, MirrorWindowState, WM_APP_NEW_FRAME, WM_APP_STOP};
use nexus_mirror_engine::engine::ActiveSession;
use nexus_mirror_engine::protocol::control::ControlMessage;
use renderer::{
    compute_window_rect_for_video, load_exe_icons, primary_monitor_work_rect, to_wide,
    D3d11MirrorRenderer,
};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

use windows::Win32::Foundation::RECT;
use windows_sys::Win32::Foundation::RECT as SYS_RECT;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, HBRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW, LoadCursorW,
    PostMessageW, RegisterClassExW, SendMessageW, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, ICON_BIG, ICON_SMALL, IDC_ARROW, MSG, SW_SHOW,
    WINDOWPLACEMENT, WM_SETICON, WNDCLASSEXW, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};

pub struct MirrorHandle {
    stop_flag: Arc<AtomicBool>,
    external_stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    audio_muted: Arc<AtomicBool>,
    screen_off: Arc<AtomicBool>,
    hwnd: Arc<AtomicIsize>,
    ctrl_tx: mpsc::Sender<ControlMessage>,
    session: Mutex<Option<ActiveSession>>,
    audio_player: Mutex<Option<NativeAudioPlayer>>,
    window_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

impl MirrorHandle {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn set_screen_power(&self, on: bool) {
        self.screen_off.store(!on, Ordering::Relaxed);
        let _ = self.ctrl_tx.try_send(ControlMessage::SetDisplayPower { on });
    }

    pub fn set_audio_muted(&self, muted: bool) {
        self.audio_muted.store(muted, Ordering::Relaxed);
        if let Ok(guard) = self.audio_player.lock() {
            if let Some(player) = guard.as_ref() {
                player.sink().set_muted(muted);
            }
        }
    }

    pub fn stop(&self) {
        self.external_stop.store(true, Ordering::SeqCst);
        if self.stop_flag.swap(true, Ordering::SeqCst) {
            return;
        }
        self.running.store(false, Ordering::SeqCst);

        if self.screen_off.swap(false, Ordering::SeqCst) {
            let _ = self.ctrl_tx.try_send(ControlMessage::SetDisplayPower { on: true });
        }

        let hwnd = self.hwnd.swap(0, Ordering::SeqCst);
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd as _, WM_APP_STOP, 0, 0) };
        }

        if let Ok(mut guard) = self.tasks.lock() {
            for t in guard.drain(..) {
                t.abort();
            }
        }
        if let Ok(mut audio_guard) = self.audio_player.lock() {
            audio_guard.take();
        }
        if let Ok(mut sess_guard) = self.session.lock() {
            if let Some(mut sess) = sess_guard.take() {
                crate::runtime::spawn(async move {
                    sess.shutdown().await;
                });
            }
        }
        if let Ok(mut wt) = self.window_thread.lock() {
            if let Some(h) = wt.take() {
                if h.thread().id() != std::thread::current().id() {
                    let _ = h.join();
                }
            }
        }
    }
}

pub async fn launch_mirror(
    mut session: ActiveSession,
    turn_screen_off: bool,
    audio_buffer_ms: u16,
    max_fps: u16,
) -> Result<Arc<MirrorHandle>, String> {
    let init_w = session.session_info.width.max(360);
    let init_h = session.session_info.height.max(640);
    let audio_codec = session.audio_codec.clone().unwrap_or_else(|| "raw".into());
    let device_name = session.device_name.clone();

    let packet_rx = std::mem::replace(&mut session.packet_rx, mpsc::channel(1).1);
    let audio_rx = session.audio_rx.take();

    let (ctrl_tx, mut ctrl_rx) = mpsc::channel::<ControlMessage>(128);
    let stop_flag = Arc::new(AtomicBool::new(false));
    let external_stop = Arc::new(AtomicBool::new(false));
    let running = Arc::new(AtomicBool::new(true));
    let audio_muted = Arc::new(AtomicBool::new(false));
    let screen_off = Arc::new(AtomicBool::new(turn_screen_off));
    let hwnd_slot = Arc::new(AtomicIsize::new(0));
    let latest_frame: Arc<Mutex<Option<DecodedVideoFrame>>> = Arc::new(Mutex::new(None));
    let frame_w = Arc::new(AtomicU32::new(init_w));
    let frame_h = Arc::new(AtomicU32::new(init_h));

    if turn_screen_off {
        let _ = session.send_control(ControlMessage::SetDisplayPower { on: false }).await;
    }

    let audio_player = if let Some(rx) = audio_rx {
        match audio_codec.as_str() {
            "raw" => start_raw_player(rx, audio_buffer_ms, audio_muted.clone()),
            "aac" | "opus" => {
                let kind = if audio_codec == "opus" { AudioCodecKind::Opus } else { AudioCodecKind::Aac };
                if let Some(player) = start_pcm_player(audio_buffer_ms, audio_muted.clone()) {
                    let sink = player.sink();
                    let stop_audio = stop_flag.clone();
                    std::thread::Builder::new()
                        .name(format!("nexus-audio-{audio_codec}"))
                        .spawn(move || {
                            let Ok(_mf) = MfSession::start() else { return; };
                            let mut dec = match AudioMfDecoder::new(kind) {
                                Ok(d) => d,
                                Err(e) => {
                                    eprintln!("[nexus-mirror] Audio decoder init failed: {e}");
                                    return;
                                }
                            };
                            let mut rx = rx;
                            while !stop_audio.load(Ordering::Relaxed) {
                                let Some(pkt) = rx.blocking_recv() else { break; };
                                match dec.decode_packet(&pkt.data, pkt.pts, pkt.is_config) {
                                    Ok(pcm) if !pcm.is_empty() => sink.push_s16le(&pcm),
                                    Ok(_) => {}
                                    Err(e) => eprintln!("[nexus-mirror] Audio frame decode warn: {e}"),
                                }
                            }
                        })
                        .ok();
                    Some(player)
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        None
    };

    let ctrl_session_sender = session.control_sender();
    let stop_ctrl = stop_flag.clone();
    let ctrl_task = crate::runtime::spawn(async move {
        let mut screen_power_on = !turn_screen_off;
        while !stop_ctrl.load(Ordering::Relaxed) {
            let Some(msg) = ctrl_rx.recv().await else { break; };
            if let ControlMessage::SetDisplayPower { on } = &msg {
                screen_power_on = *on;
            }
            let _ = ctrl_session_sender.send(msg).await;
        }
        if !screen_power_on {
            let _ = ctrl_session_sender.send(ControlMessage::SetDisplayPower { on: true }).await;
        }
    });

    let stop_dec = stop_flag.clone();
    let latest_for_dec = latest_frame.clone();
    let hwnd_for_dec = hwnd_slot.clone();
    let fw_dec = frame_w.clone();
    let fh_dec = frame_h.clone();
    std::thread::Builder::new()
        .name("nexus-h264-decoder".to_string())
        .spawn(move || {
            let Ok(_mf) = MfSession::start() else {
                eprintln!("[nexus-mirror] MFStartup failed on video decoder thread");
                return;
            };
            let mut decoder = match H264MfDecoder::new(init_w, init_h) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("[nexus-mirror] H264MfDecoder init failed: {e}");
                    return;
                }
            };
            let mut rx = packet_rx;
            while !stop_dec.load(Ordering::Relaxed) {
                let Some(pkt) = rx.blocking_recv() else { break; };
                match decoder.decode_packet(&pkt.data, pkt.pts, pkt.is_config, pkt.is_key_frame) {
                    Ok(frames) => {
                        if let Some(frame) = frames.into_iter().last() {
                            fw_dec.store(frame.width.max(1), Ordering::Relaxed);
                            fh_dec.store(frame.height.max(1), Ordering::Relaxed);
                            if let Ok(mut guard) = latest_for_dec.lock() {
                                *guard = Some(frame);
                            }
                            let h = hwnd_for_dec.load(Ordering::Relaxed);
                            if h != 0 {
                                unsafe { PostMessageW(h as _, WM_APP_NEW_FRAME, 0, 0) };
                            }
                        }
                    }
                    Err(e) => eprintln!("[nexus-mirror] Video decode warn: {e}"),
                }
            }
            let _ = decoder.flush();
        })
        .map_err(|e| format!("Failed to spawn H264 decoder thread: {e}"))?;

    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let hwnd_for_ui = hwnd_slot.clone();
    let latest_for_ui = latest_frame.clone();
    let stop_for_ui = stop_flag.clone();
    let external_stop_for_ui = external_stop.clone();
    let running_for_ui = running.clone();
    let screen_off_for_ui = screen_off.clone();
    let ctrl_for_ui = ctrl_tx.clone();
    let _ = max_fps;

    let window_thread = std::thread::Builder::new()
        .name("nexus-mirror-win32".to_string())
        .spawn(move || {
            run_native_mirror_window(
                &device_name,
                init_w,
                init_h,
                hwnd_for_ui,
                latest_for_ui,
                stop_for_ui,
                external_stop_for_ui,
                running_for_ui,
                screen_off_for_ui,
                ctrl_for_ui,
                ready_tx,
            );
        })
        .map_err(|e| format!("Failed to spawn native mirror window thread: {e}"))?;

    match ready_rx.await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            stop_flag.store(true, Ordering::SeqCst);
            running.store(false, Ordering::SeqCst);
            ctrl_task.abort();
            let _ = window_thread.join();
            return Err(e);
        }
        Err(_) => {
            stop_flag.store(true, Ordering::SeqCst);
            running.store(false, Ordering::SeqCst);
            ctrl_task.abort();
            let _ = window_thread.join();
            return Err("Mirror window thread aborted during initialization".into());
        }
    }

    let handle = Arc::new(MirrorHandle {
        stop_flag,
        external_stop,
        running,
        audio_muted,
        screen_off,
        hwnd: hwnd_slot,
        ctrl_tx,
        session: Mutex::new(Some(session)),
        audio_player: Mutex::new(audio_player),
        window_thread: Mutex::new(Some(window_thread)),
        tasks: Mutex::new(vec![ctrl_task]),
    });

    let handle_weak = Arc::downgrade(&handle);
    std::thread::Builder::new()
        .name("nexus-mirror-watchdog".to_string())
        .spawn(move || {
            while let Some(strong) = handle_weak.upgrade() {
                let intentional_stop = strong.stop_flag.load(Ordering::Relaxed);
                if !strong.is_running() || intentional_stop {
                    strong.stop();
                    if !intentional_stop {
                        crate::events::emit_scrcpy_stopped();
                    }
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
        })
        .ok();

    Ok(handle)
}

#[allow(clippy::too_many_arguments)]
fn run_native_mirror_window(
    device_name: &str,
    init_w: u32,
    init_h: u32,
    hwnd_slot: Arc<AtomicIsize>,
    latest_frame: Arc<Mutex<Option<DecodedVideoFrame>>>,
    stop_flag: Arc<AtomicBool>,
    external_stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    screen_off: Arc<AtomicBool>,
    ctrl_tx: mpsc::Sender<ControlMessage>,
    ready_tx: tokio::sync::oneshot::Sender<Result<(), String>>,
) {
    let class_name = to_wide("InexLinkNativeMirrorClass");
    let title_str = if device_name.trim().is_empty() {
        "Inex Link Screen Mirror".to_string()
    } else {
        format!("Inex Link Screen Mirror ({})", device_name.trim())
    };
    let title = to_wide(&title_str);
    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let (icon_big, icon_small) = load_exe_icons();
    let black_brush: HBRUSH = unsafe { CreateSolidBrush(0x0000_0000) };

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(mirror_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon_big,
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: black_brush,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: icon_small,
    };
    unsafe { RegisterClassExW(&wc) };

    let work = primary_monitor_work_rect();
    let (win_x, win_y, win_w, win_h) =
        compute_window_rect_for_video(init_w, init_h, work, None, WS_OVERLAPPEDWINDOW, WS_EX_APPWINDOW);

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            win_x,
            win_y,
            win_w,
            win_h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        let _ = ready_tx.send(Err("CreateWindowExW failed for mirror window".into()));
        running.store(false, Ordering::SeqCst);
        return;
    }

    let dark: i32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        if !icon_big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon_big as isize);
        }
        if !icon_small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_small as isize);
        }
    }

    let mut client: SYS_RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut client) };
    let client_w = (client.right - client.left).max(1) as u32;
    let client_h = (client.bottom - client.top).max(1) as u32;

    let renderer = match D3d11MirrorRenderer::new(hwnd as isize, client_w, client_h) {
        Ok(r) => r,
        Err(e) => {
            unsafe { DestroyWindow(hwnd) };
            let _ = ready_tx.send(Err(e));
            running.store(false, Ordering::SeqCst);
            return;
        }
    };

    let state = Box::new(MirrorWindowState {
        hwnd,
        renderer,
        latest_frame,
        stop_flag: stop_flag.clone(),
        running: running.clone(),
        screen_off,
        ctrl_tx,
        video_w: init_w,
        video_h: init_h,
        dest_rect: RECT { left: 0, top: 0, right: client_w as i32, bottom: client_h as i32 },
        client_w,
        client_h,
        left_down: false,
        mouse_buttons: 0,
        is_fullscreen: false,
        saved_style: WS_OVERLAPPEDWINDOW,
        saved_placement: unsafe {
            let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
            wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            wp
        },
    });
    let state_ptr = Box::into_raw(state);
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize) };

    hwnd_slot.store(hwnd as isize, Ordering::SeqCst);
    unsafe { ShowWindow(hwnd, SW_SHOW) };
    let _ = ready_tx.send(Ok(()));

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let ret = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if ret <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let stopped_externally = external_stop.load(Ordering::SeqCst);
    hwnd_slot.store(0, Ordering::SeqCst);
    running.store(false, Ordering::SeqCst);
    stop_flag.store(true, Ordering::SeqCst);
    if !stopped_externally {
        crate::events::emit_scrcpy_stopped();
    }

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(state_ptr));
    }
}
