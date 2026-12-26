//! D3D11 NV12 video-processor swapchain renderer and monitor/window geometry helpers for Screen Mirror.

use crate::modules::mirror_decoder::DecodedVideoFrame;
use windows::core::Interface;
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView, ID3D11Resource,
    ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDevice, ID3D11VideoProcessor,
    ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_PLAYBACK_NORMAL, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory2, IDXGISwapChain1, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT,
    DXGI_SCALING_NONE, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows_sys::Win32::Foundation::{POINT as SYS_POINT, RECT as SYS_RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::Shell::ExtractIconExW;
use windows_sys::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx;

pub(super) struct D3d11MirrorRenderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    vp_enum: Option<ID3D11VideoProcessorEnumerator>,
    vp: Option<ID3D11VideoProcessor>,
    output_view: Option<ID3D11VideoProcessorOutputView>,
    nv12_tex: Option<ID3D11Texture2D>,
    nv12_view: Option<ID3D11VideoProcessorInputView>,
    coded_w: u32,
    coded_h: u32,
    last_frame: Option<DecodedVideoFrame>,
}

impl D3d11MirrorRenderer {
    pub(super) fn new(hwnd_raw: isize, client_w: u32, client_h: u32) -> Result<Self, String> {
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        let levels = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];

        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;

        let hr = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        if hr.is_err() {
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            }
            .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;
        }

        let device = device.ok_or_else(|| "D3D11CreateDevice returned null device".to_string())?;
        let context =
            context.ok_or_else(|| "D3D11CreateDevice returned null context".to_string())?;

        let video_device: ID3D11VideoDevice = device
            .cast()
            .map_err(|e| format!("ID3D11VideoDevice unavailable on GPU: {e}"))?;
        let video_context: ID3D11VideoContext = context
            .cast()
            .map_err(|e| format!("ID3D11VideoContext unavailable: {e}"))?;

        let factory: IDXGIFactory2 =
            unsafe { CreateDXGIFactory1() }.map_err(|e| format!("CreateDXGIFactory1: {e}"))?;
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
        }

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: client_w.max(1),
            Height: client_h.max(1),
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_NONE,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        let swap_chain = unsafe { factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None) }
            .map_err(|e| format!("CreateSwapChainForHwnd failed: {e}"))?;

        let mut renderer = Self {
            device,
            context,
            swap_chain,
            rtv: None,
            video_device,
            video_context,
            vp_enum: None,
            vp: None,
            output_view: None,
            nv12_tex: None,
            nv12_view: None,
            coded_w: 0,
            coded_h: 0,
            last_frame: None,
        };
        renderer.rebuild_backbuffer_views()?;
        Ok(renderer)
    }

    fn rebuild_backbuffer_views(&mut self) -> Result<(), String> {
        self.output_view = None;
        self.rtv = None;

        let backbuffer: ID3D11Texture2D = unsafe { self.swap_chain.GetBuffer(0) }
            .map_err(|e| format!("SwapChain GetBuffer failed: {e}"))?;
        let mut rtv: Option<ID3D11RenderTargetView> = None;
        unsafe {
            self.device
                .CreateRenderTargetView(&backbuffer, None, Some(&mut rtv))
                .map_err(|e| format!("CreateRenderTargetView failed: {e}"))?;
        }
        self.rtv = rtv;

        if let Some(vp_enum) = &self.vp_enum {
            let ov_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: Default::default(),
            };
            let res: ID3D11Resource = backbuffer
                .cast()
                .map_err(|e| format!("Backbuffer Resource cast: {e}"))?;
            let mut ov: Option<ID3D11VideoProcessorOutputView> = None;
            unsafe {
                self.video_device
                    .CreateVideoProcessorOutputView(&res, vp_enum, &ov_desc, Some(&mut ov))
                    .map_err(|e| format!("CreateVideoProcessorOutputView failed: {e}"))?;
            }
            self.output_view = ov;
        }
        Ok(())
    }

    fn ensure_video_processor(
        &mut self,
        coded_w: u32,
        coded_h: u32,
        out_w: u32,
        out_h: u32,
    ) -> Result<(), String> {
        if self.nv12_tex.is_some()
            && self.coded_w == coded_w
            && self.coded_h == coded_h
            && self.vp.is_some()
            && self.output_view.is_some()
        {
            return Ok(());
        }

        if self.vp.is_none() || self.coded_w != coded_w || self.coded_h != coded_h {
            self.nv12_view = None;
            self.nv12_tex = None;
            self.output_view = None;
            self.vp = None;
            self.vp_enum = None;

            let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL {
                    Numerator: 60,
                    Denominator: 1,
                },
                InputWidth: coded_w,
                InputHeight: coded_h,
                OutputFrameRate: DXGI_RATIONAL {
                    Numerator: 60,
                    Denominator: 1,
                },
                OutputWidth: out_w.max(1),
                OutputHeight: out_h.max(1),
                Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            };
            let vp_enum = unsafe { self.video_device.CreateVideoProcessorEnumerator(&content) }
                .map_err(|e| format!("CreateVideoProcessorEnumerator: {e}"))?;
            let vp = unsafe { self.video_device.CreateVideoProcessor(&vp_enum, 0) }
                .map_err(|e| format!("CreateVideoProcessor: {e}"))?;

            let tex_desc = D3D11_TEXTURE2D_DESC {
                Width: coded_w,
                Height: coded_h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: 0,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex: Option<ID3D11Texture2D> = None;
            unsafe {
                self.device
                    .CreateTexture2D(&tex_desc, None, Some(&mut tex))
                    .map_err(|e| format!("CreateTexture2D NV12 failed: {e}"))?;
            }
            let tex = tex.ok_or_else(|| "NV12 texture null".to_string())?;
            let tex_res: ID3D11Resource = tex
                .cast()
                .map_err(|e| format!("NV12 texture Resource cast: {e}"))?;

            let iv_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: Default::default(),
            };
            let mut iv: Option<ID3D11VideoProcessorInputView> = None;
            unsafe {
                self.video_device
                    .CreateVideoProcessorInputView(&tex_res, &vp_enum, &iv_desc, Some(&mut iv))
                    .map_err(|e| format!("CreateVideoProcessorInputView failed: {e}"))?;
            }

            self.vp_enum = Some(vp_enum);
            self.vp = Some(vp);
            self.nv12_tex = Some(tex);
            self.nv12_view = iv;
            self.coded_w = coded_w;
            self.coded_h = coded_h;
        }

        if self.output_view.is_none() {
            self.rebuild_backbuffer_views()?;
        }
        Ok(())
    }

    pub(super) fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.output_view = None;
        self.rtv = None;
        unsafe {
            self.swap_chain
                .ResizeBuffers(
                    0,
                    width.max(1),
                    height.max(1),
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
                .map_err(|e| format!("ResizeBuffers failed: {e}"))?;
        }
        self.rebuild_backbuffer_views()
    }

    pub(super) fn render_nv12(
        &mut self,
        frame: &DecodedVideoFrame,
        dest_rect: RECT,
        client_w: u32,
        client_h: u32,
    ) -> Result<(), String> {
        self.ensure_video_processor(frame.coded_width, frame.coded_height, client_w, client_h)?;

        if let Some(tex) = &self.nv12_tex {
            unsafe {
                self.context.UpdateSubresource(
                    tex,
                    0,
                    None,
                    frame.nv12_data.as_ptr().cast(),
                    frame.stride,
                    frame.stride.saturating_mul(frame.coded_height),
                );
            }
        }
        self.last_frame = Some(frame.clone());
        self.present_current(frame, dest_rect, client_w, client_h)
    }

    pub(super) fn redraw_last(&self, dest_rect: RECT, client_w: u32, client_h: u32) -> Result<(), String> {
        if let Some(frame) = &self.last_frame {
            self.present_current(frame, dest_rect, client_w, client_h)
        } else {
            if let Some(rtv) = &self.rtv {
                unsafe {
                    self.context.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0]);
                    self.swap_chain
                        .Present(0, DXGI_PRESENT(0))
                        .ok()
                        .map_err(|e| format!("Present clear failed: {e}"))?;
                }
            }
            Ok(())
        }
    }

    fn present_current(
        &self,
        frame: &DecodedVideoFrame,
        dest_rect: RECT,
        client_w: u32,
        client_h: u32,
    ) -> Result<(), String> {
        let (Some(vp), Some(iv), Some(ov)) = (&self.vp, &self.nv12_view, &self.output_view) else {
            return Ok(());
        };
        if let Some(rtv) = &self.rtv {
            unsafe {
                self.context
                    .ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0]);
            }
        }

        let src_rect = RECT {
            left: frame.crop_x as i32,
            top: frame.crop_y as i32,
            right: (frame.crop_x + frame.width) as i32,
            bottom: (frame.crop_y + frame.height) as i32,
        };
        let target_rect = RECT {
            left: 0,
            top: 0,
            right: client_w as i32,
            bottom: client_h as i32,
        };

        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            OutputIndex: 0,
            InputFrameOrField: 0,
            PastFrames: 0,
            FutureFrames: 0,
            ppPastSurfaces: std::ptr::null_mut(),
            pInputSurface: std::mem::ManuallyDrop::new(Some(iv.clone())),
            ppFutureSurfaces: std::ptr::null_mut(),
            ppPastSurfacesRight: std::ptr::null_mut(),
            pInputSurfaceRight: std::mem::ManuallyDrop::new(None),
            ppFutureSurfacesRight: std::ptr::null_mut(),
        }];

        let res = unsafe {
            self.video_context
                .VideoProcessorSetStreamSourceRect(vp, 0, true, Some(&src_rect));
            self.video_context
                .VideoProcessorSetStreamDestRect(vp, 0, true, Some(&dest_rect));
            self.video_context
                .VideoProcessorSetOutputTargetRect(vp, true, Some(&target_rect));
            self.video_context.VideoProcessorBlt(vp, ov, 0, &streams)
        };

        let _ = unsafe { std::mem::ManuallyDrop::take(&mut streams[0].pInputSurface) };
        let _ = unsafe { std::mem::ManuallyDrop::take(&mut streams[0].pInputSurfaceRight) };

        res.map_err(|e| format!("VideoProcessorBlt failed: {e}"))?;
        unsafe {
            self.swap_chain
                .Present(0, DXGI_PRESENT(0))
                .ok()
                .map_err(|e| format!("SwapChain Present failed: {e}"))?;
        }
        Ok(())
    }
}

pub(super) fn compute_letterbox_rect(video_w: u32, video_h: u32, client_w: u32, client_h: u32) -> RECT {
    let vw = video_w.max(1) as f64;
    let vh = video_h.max(1) as f64;
    let cw = client_w.max(1) as f64;
    let ch = client_h.max(1) as f64;

    let scale = (cw / vw).min(ch / vh);
    let draw_w = (vw * scale).round().max(1.0) as i32;
    let draw_h = (vh * scale).round().max(1.0) as i32;
    let left = ((client_w as i32 - draw_w) / 2).max(0);
    let top = ((client_h as i32 - draw_h) / 2).max(0);
    RECT {
        left,
        top,
        right: left + draw_w,
        bottom: top + draw_h,
    }
}

pub(super) fn compute_window_rect_for_video(
    video_w: u32,
    video_h: u32,
    work: SYS_RECT,
    center: Option<(i32, i32)>,
    style: u32,
    ex_style: u32,
) -> (i32, i32, i32, i32) {
    let work_w = (work.right - work.left).max(400) as f64;
    let work_h = (work.bottom - work.top).max(400) as f64;
    let max_cw = work_w * 0.85;
    let max_ch = work_h * 0.85;

    let vw = video_w.max(1) as f64;
    let vh = video_h.max(1) as f64;
    let scale = (max_cw / vw).min(max_ch / vh).min(1.0);
    let client_w = (vw * scale).round().max(240.0) as i32;
    let client_h = (vh * scale).round().max(240.0) as i32;

    let mut wr = SYS_RECT {
        left: 0,
        top: 0,
        right: client_w,
        bottom: client_h,
    };
    unsafe { AdjustWindowRectEx(&mut wr, style, 0, ex_style) };
    let total_w = wr.right - wr.left;
    let total_h = wr.bottom - wr.top;

    let (cx, cy) = center.unwrap_or(((work.left + work.right) / 2, (work.top + work.bottom) / 2));
    let x = (cx - total_w / 2).clamp(work.left, (work.right - total_w).max(work.left));
    let y = (cy - total_h / 2).clamp(work.top, (work.bottom - total_h).max(work.top));
    (x, y, total_w, total_h)
}

fn monitor_info_for_handle(hmon: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<MONITORINFO> {
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if unsafe { GetMonitorInfoW(hmon, &mut info) } != 0 {
        Some(info)
    } else {
        None
    }
}

pub(super) fn primary_monitor_work_rect() -> SYS_RECT {
    let hmon = unsafe { MonitorFromPoint(SYS_POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONEAREST) };
    monitor_info_for_handle(hmon)
        .map(|i| i.rcWork)
        .unwrap_or(SYS_RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        })
}

pub(super) fn monitor_work_rect_for_window(hwnd: windows_sys::Win32::Foundation::HWND) -> SYS_RECT {
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    monitor_info_for_handle(hmon)
        .map(|i| i.rcWork)
        .unwrap_or_else(primary_monitor_work_rect)
}

pub(super) fn monitor_full_rect_for_window(hwnd: windows_sys::Win32::Foundation::HWND) -> SYS_RECT {
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    monitor_info_for_handle(hmon)
        .map(|i| i.rcMonitor)
        .unwrap_or_else(primary_monitor_work_rect)
}

pub(super) fn load_exe_icons() -> (
    windows_sys::Win32::UI::WindowsAndMessaging::HICON,
    windows_sys::Win32::UI::WindowsAndMessaging::HICON,
) {
    let Ok(exe) = std::env::current_exe() else {
        return (std::ptr::null_mut(), std::ptr::null_mut());
    };
    let wpath = to_wide(&exe.to_string_lossy());
    let mut big = std::ptr::null_mut();
    let mut small = std::ptr::null_mut();
    let count = unsafe { ExtractIconExW(wpath.as_ptr(), 0, &mut big, &mut small, 1) };
    if count == 0 {
        (std::ptr::null_mut(), std::ptr::null_mut())
    } else {
        (big, small)
    }
}

pub(super) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
