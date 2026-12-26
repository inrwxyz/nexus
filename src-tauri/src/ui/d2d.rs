//! Crisp Win32 Direct2D / DirectWrite / WIC rendering helper.

use crate::ui::theme::{Rgba, Theme};
use std::collections::HashMap;
use windows::core::{Interface, HSTRING};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1Layer, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LAYER_PARAMETERS, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FormatKey {
    family: &'static str,
    size_px_x10: u32,
    bold: bool,
    align: u8,
    vcenter: bool,
    wrap: bool,
}

pub struct D2d {
    d2d_factory: ID2D1Factory1,
    dwrite: IDWriteFactory,
    wic: Option<IWICImagingFactory>,
    _d3d_device: ID3D11Device,
    swap_chain: IDXGISwapChain1,
    dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    pub rt: ID2D1DeviceContext,
    target_bmp: Option<ID2D1Bitmap1>,
    premultiplied: bool,
    swap_w: u32,
    swap_h: u32,
    brush: ID2D1SolidColorBrush,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
}

fn bind_swapchain_target(
    rt: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
    premultiplied: bool,
) -> Result<ID2D1Bitmap1, String> {
    unsafe {
        let surface: IDXGISurface = swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("GetBuffer: {e}"))?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: if premultiplied {
                    D2D1_ALPHA_MODE_PREMULTIPLIED
                } else {
                    D2D1_ALPHA_MODE_IGNORE
                },
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let bmp = rt
            .CreateBitmapFromDxgiSurface(&surface, Some(&props))
            .map_err(|e| format!("CreateBitmapFromDxgiSurface: {e}"))?;
        rt.SetTarget(&bmp);
        Ok(bmp)
    }
}

pub fn qr_layout_px(size: usize, box_sz: f32, scale: f32) -> (f32, f32, f32) {
    let quiet: f32 = 4.0;
    let total = size as f32 + quiet * 2.0;
    let s = if scale.is_finite() && scale > 0.5 { scale } else { 1.0 };
    let box_px = (box_sz * s).floor();
    let cell_px = (box_px / total).floor().max(1.0);
    let grid_px = cell_px * (size as f32);
    let pad_px = ((box_px - grid_px) * 0.5).floor();
    (cell_px, pad_px, s)
}

impl D2d {
    pub fn new(hwnd: isize, w: u32, h: u32) -> Result<Self, String> {
        Self::new_with_alpha(hwnd, w, h, false)
    }

    pub fn new_alpha(hwnd: isize, w: u32, h: u32) -> Result<Self, String> {
        Self::new_with_alpha(hwnd, w, h, true)
    }

    fn new_with_alpha(hwnd: isize, w: u32, h: u32, premultiplied: bool) -> Result<Self, String> {
        unsafe {
            let mut d3d_device: Option<ID3D11Device> = None;
            let hr = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                None,
            );
            if hr.is_err() || d3d_device.is_none() {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_device),
                    None,
                    None,
                )
                .map_err(|e| format!("D3D11CreateDevice WARP: {e}"))?;
            }
            let d3d_device = d3d_device.ok_or_else(|| "D3D11CreateDevice returned None".to_string())?;
            let dxgi_device: IDXGIDevice = d3d_device
                .cast()
                .map_err(|e| format!("cast IDXGIDevice: {e}"))?;
            let adapter = dxgi_device
                .GetAdapter()
                .map_err(|e| format!("GetAdapter: {e}"))?;
            let dxgi_factory: IDXGIFactory2 = adapter
                .GetParent()
                .map_err(|e| format!("GetParent IDXGIFactory2: {e}"))?;

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: if premultiplied {
                    DXGI_ALPHA_MODE_PREMULTIPLIED
                } else {
                    DXGI_ALPHA_MODE_IGNORE
                },
                ..Default::default()
            };
            let swap_chain = dxgi_factory
                .CreateSwapChainForComposition(&dxgi_device, &desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition: {e}"))?;

            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let d2d_device: ID2D1Device = d2d_factory
                .CreateDevice(&dxgi_device)
                .map_err(|e| format!("CreateDevice: {e}"))?;
            let rt: ID2D1DeviceContext = d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext: {e}"))?;
            rt.SetTextAntialiasMode(if premultiplied {
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE
            } else {
                D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE
            });

            let target_bmp = bind_swapchain_target(&rt, &swap_chain, premultiplied)?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)
                .map_err(|e| format!("DCompositionCreateDevice: {e}"))?;
            let dcomp_target = dcomp_device
                .CreateTargetForHwnd(HWND(hwnd as *mut _), true)
                .map_err(|e| format!("CreateTargetForHwnd: {e}"))?;
            let dcomp_visual = dcomp_device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual: {e}"))?;
            dcomp_visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("SetContent: {e}"))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("SetRoot: {e}"))?;
            dcomp_device
                .Commit()
                .map_err(|e| format!("Commit: {e}"))?;

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let brush = rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                    None,
                )
                .map_err(|e| format!("CreateSolidColorBrush: {e}"))?;
            let wic: Option<IWICImagingFactory> =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();

            Ok(Self {
                d2d_factory,
                dwrite,
                wic,
                _d3d_device: d3d_device,
                swap_chain,
                dcomp_device,
                _dcomp_target: dcomp_target,
                _dcomp_visual: dcomp_visual,
                rt,
                target_bmp: Some(target_bmp),
                premultiplied,
                swap_w: w.max(1),
                swap_h: h.max(1),
                brush,
                formats: HashMap::new(),
            })
        }
    }

    pub fn set_scale(&self, scale: f32) {
        let s = scale.clamp(0.75, 3.0);
        let m = Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: 0.0,
            M32: 0.0,
        };
        unsafe {
            self.rt.SetTransform(&m);
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        let nw = w.max(1);
        let nh = h.max(1);
        if nw == self.swap_w && nh == self.swap_h && self.target_bmp.is_some() {
            return;
        }
        unsafe {
            self.rt.SetTarget(None);
            self.target_bmp = None;
            let _ = self.swap_chain.ResizeBuffers(
                2,
                nw,
                nh,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_SWAP_CHAIN_FLAG(0),
            );
            if let Ok(bmp) = bind_swapchain_target(&self.rt, &self.swap_chain, self.premultiplied) {
                self.target_bmp = Some(bmp);
                self.swap_w = nw;
                self.swap_h = nh;
            }
        }
    }

    pub fn begin(&self, clear: Rgba) {
        let c = clear.d2d();
        let opaque = D2D1_COLOR_F {
            r: c.r,
            g: c.g,
            b: c.b,
            a: 1.0,
        };
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&opaque));
        }
    }

    pub fn begin_transparent(&self) {
        let clear = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&clear));
        }
    }

    fn build_rounded_rect_geo(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: (f32, f32, f32, f32),
    ) -> Option<ID2D1PathGeometry> {
        let (r_tl, r_tr, r_br, r_bl) = radii;
        let max_r = (w.min(h) * 0.5).max(0.0);
        let tl = r_tl.clamp(0.0, max_r);
        let tr = r_tr.clamp(0.0, max_r);
        let br = r_br.clamp(0.0, max_r);
        let bl = r_bl.clamp(0.0, max_r);
        let arc_to = |pt: D2D_POINT_2F, r: f32| D2D1_ARC_SEGMENT {
            point: pt,
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        unsafe {
            let geo = self.d2d_factory.CreatePathGeometry().ok()?;
            let sink = geo.Open().ok()?;
            sink.BeginFigure(D2D_POINT_2F { x: x + tl, y }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: x + w - tr, y });
            if tr > 0.0 {
                sink.AddArc(&arc_to(D2D_POINT_2F { x: x + w, y: y + tr }, tr));
            }
            sink.AddLine(D2D_POINT_2F { x: x + w, y: y + h - br });
            if br > 0.0 {
                sink.AddArc(&arc_to(D2D_POINT_2F { x: x + w - br, y: y + h }, br));
            }
            sink.AddLine(D2D_POINT_2F { x: x + bl, y: y + h });
            if bl > 0.0 {
                sink.AddArc(&arc_to(D2D_POINT_2F { x, y: y + h - bl }, bl));
            }
            sink.AddLine(D2D_POINT_2F { x, y: y + tl });
            if tl > 0.0 {
                sink.AddArc(&arc_to(D2D_POINT_2F { x: x + tl, y }, tl));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().ok()?;
            Some(geo.into())
        }
    }

    /// Draws the opaque anodized metal shell clipped to independent per-corner radii (0px flush on docked side, 10px soft on open side).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_metal_shell_rounded(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: (f32, f32, f32, f32),
        t: &Theme,
        border_col: Rgba,
        dock_edge: Option<&str>,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (tl, tr, br, bl) = radii;
        let (fx, fy, fw, fh) = match dock_edge {
            Some("right") => (x, y, w + 1.5, h),
            Some("left") => (x - 1.5, y, w + 1.5, h),
            Some("top") => (x, y - 1.5, w, h + 1.5),
            _ => (x, y, w, h),
        };
        let Some(geo) = self.build_rounded_rect_geo(fx, fy, fw, fh, (tl, tr, br, bl)) else {
            self.draw_metal_shell(fx, fy, fw, fh, t);
            return;
        };
        unsafe {
            let layer: Result<ID2D1Layer, _> = self.rt.CreateLayer(None);
            if let Ok(layer) = layer {
                let params = D2D1_LAYER_PARAMETERS {
                    contentBounds: D2D_RECT_F {
                        left: fx,
                        top: fy,
                        right: fx + fw,
                        bottom: fy + fh,
                    },
                    geometricMask: std::mem::ManuallyDrop::new(Some(geo.clone().into())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: Default::default(),
                };
                ID2D1RenderTarget::PushLayer(&self.rt, &params, &layer);
                self.draw_metal_shell(fx, fy, fw, fh, t);
                ID2D1RenderTarget::PopLayer(&self.rt);
                let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
                let _ = std::mem::ManuallyDrop::into_inner(params.opacityBrush);
            } else {
                self.draw_metal_shell(fx, fy, fw, fh, t);
            }
            // Draw crisp 1px rounded hairline border, masking out the docked screen edge flush.
            let pad = 0.5;
            if let Some(stroke_geo) = self.build_rounded_rect_geo(
                x + pad,
                y + pad,
                (w - 1.0).max(0.0),
                (h - 1.0).max(0.0),
                (
                    (tl - pad).max(0.0),
                    (tr - pad).max(0.0),
                    (br - pad).max(0.0),
                    (bl - pad).max(0.0),
                ),
            ) {
                let clip_dock = match dock_edge {
                    Some("right") => Some((x, y, w - 1.0, h)),
                    Some("left") => Some((x + 1.0, y, w - 1.0, h)),
                    Some("top") => Some((x, y + 1.0, w, h - 1.0)),
                    _ => None,
                };
                if let Some((cx, cy, cw, ch)) = clip_dock {
                    self.push_clip(cx, cy, cw, ch);
                }
                self.brush.SetColor(&border_col.d2d());
                self.rt.DrawGeometry(&stroke_geo, &self.brush, 1.0, None);
                if clip_dock.is_some() {
                    self.pop_clip();
                }
            }
        }
    }

    /// Draws the opaque 2-layer anodized metal shell (diagonal base + top sheen + radial glow).
    pub fn draw_metal_shell(&self, x: f32, y: f32, w: f32, h: f32, t: &Theme) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        // Exact CSS linear-gradient(155deg, shell_a 0%, shell_b 52%, shell_c 100%)
        let ang = 155.0_f32.to_radians();
        let dx = ang.sin();
        let dy = -ang.cos();
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let half_len = 0.5 * ((w * dx).abs() + (h * dy).abs());
        let base_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: t.shell_a.d2d() },
            D2D1_GRADIENT_STOP { position: 0.52, color: t.shell_b.d2d() },
            D2D1_GRADIENT_STOP { position: 1.0, color: t.shell_c.d2d() },
        ];
        unsafe {
            if let Ok(col) = ID2D1RenderTarget::CreateGradientStopCollection(
                &self.rt,
                &base_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: cx - dx * half_len, y: cy - dy * half_len },
                    endPoint: D2D_POINT_2F { x: cx + dx * half_len, y: cy + dy * half_len },
                };
                if let Ok(brush) = self.rt.CreateLinearGradientBrush(&props, None, &col) {
                    self.rt.FillRectangle(&rect, &brush);
                }
            }

            let top_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: t.shell_top_tint.d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 } },
            ];
            if let Ok(col) = ID2D1RenderTarget::CreateGradientStopCollection(
                &self.rt,
                &top_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x, y },
                    endPoint: D2D_POINT_2F { x, y: y + h * t.shell_top_stop },
                };
                if let Ok(brush) = self.rt.CreateLinearGradientBrush(&props, None, &col) {
                    self.rt.FillRectangle(&rect, &brush);
                }
            }

            let glow_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: t.shell_glow.d2d() },
                D2D1_GRADIENT_STOP { position: 0.68, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 } },
            ];
            if let Ok(col) = ID2D1RenderTarget::CreateGradientStopCollection(
                &self.rt,
                &glow_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: D2D_POINT_2F { x: x + w * 0.14, y: y - h * 0.06 },
                    gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    radiusX: (w * 0.58).max(1.0),
                    radiusY: (h * 0.42).max(1.0),
                };
                if let Ok(brush) = self.rt.CreateRadialGradientBrush(&props, None, &col) {
                    self.rt.FillRectangle(&rect, &brush);
                }
            }
        }
    }

    pub fn end(&self) -> bool {
        unsafe {
            if self.rt.EndDraw(None, None).is_err() {
                return false;
            }
            let _ = self.swap_chain.Present(1, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0));
            let _ = self.dcomp_device.Commit();
            true
        }
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, col: Rgba) {
        if w <= 0.0 || h <= 0.0 || col.a == 0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.FillRectangle(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                &self.brush,
            );
        }
    }

    pub fn stroke_rect(&self, x: f32, y: f32, w: f32, h: f32, col: Rgba, sw: f32) {
        if w <= 0.0 || h <= 0.0 || col.a == 0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            let o = sw * 0.5;
            self.rt.DrawRectangle(
                &D2D_RECT_F {
                    left: x + o,
                    top: y + o,
                    right: x + w - o,
                    bottom: y + h - o,
                },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn fill_rounded(&self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Rgba) {
        if w <= 0.0 || h <= 0.0 || col.a == 0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + h,
                    },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stroke_rounded(&self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Rgba, sw: f32) {
        if w <= 0.0 || h <= 0.0 || col.a == 0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            let o = sw * 0.5;
            self.rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x + o,
                        top: y + o,
                        right: x + w - o,
                        bottom: y + h - o,
                    },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, col: Rgba) {
        if r <= 0.0 || col.a == 0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
            );
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, r: f32, col: Rgba, sw: f32) {
        if r <= 0.0 || col.a == 0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn draw_line(&self, x0: f32, y0: f32, x1: f32, y1: f32, col: Rgba, sw: f32) {
        if col.a == 0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawLine(
                D2D_POINT_2F { x: x0, y: y0 },
                D2D_POINT_2F { x: x1, y: y1 },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn stroke_polyline(&self, pts: &[(f32, f32)], col: Rgba, sw: f32) {
        self.stroke_path(pts, false, col, sw);
    }

    pub fn stroke_polygon(&self, pts: &[(f32, f32)], col: Rgba, sw: f32) {
        self.stroke_path(pts, true, col, sw);
    }

    fn stroke_path(&self, pts: &[(f32, f32)], closed: bool, col: Rgba, sw: f32) {
        if pts.len() < 2 || col.a == 0 {
            return;
        }
        unsafe {
            let Ok(geo) = self.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else {
                return;
            };
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: pts[0].0,
                    y: pts[0].1,
                },
                if closed {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            for &(x, y) in &pts[1..] {
                sink.AddLine(D2D_POINT_2F { x, y });
            }
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            if sink.Close().is_ok() {
                self.brush.SetColor(&col.d2d());
                self.rt.DrawGeometry(&geo, &self.brush, sw, None);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stroke_arc(
        &self,
        start: (f32, f32),
        end: (f32, f32),
        rx: f32,
        ry: f32,
        large: bool,
        cw: bool,
        col: Rgba,
        sw: f32,
    ) {
        if col.a == 0 {
            return;
        }
        unsafe {
            let Ok(geo) = self.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else {
                return;
            };
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: start.0,
                    y: start.1,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: end.0, y: end.1 },
                size: D2D_SIZE_F {
                    width: rx,
                    height: ry,
                },
                rotationAngle: 0.0,
                sweepDirection: if cw {
                    D2D1_SWEEP_DIRECTION_CLOCKWISE
                } else {
                    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                },
                arcSize: if large {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                self.brush.SetColor(&col.d2d());
                self.rt.DrawGeometry(&geo, &self.brush, sw, None);
            }
        }
    }

    pub fn push_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            self.rt.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.rt.PopAxisAlignedClip();
        }
    }

    fn format(
        &mut self,
        family: &'static str,
        size: f32,
        bold: bool,
        align: TextAlign,
        vcenter: bool,
        wrap: bool,
    ) -> Option<IDWriteTextFormat> {
        let key = FormatKey {
            family,
            size_px_x10: (size * 10.0).round() as u32,
            bold,
            align: match align {
                TextAlign::Left => 0,
                TextAlign::Center => 1,
                TextAlign::Right => 2,
            },
            vcenter,
            wrap,
        };
        if let Some(f) = self.formats.get(&key) {
            return Some(f.clone());
        }
        unsafe {
            let fam = HSTRING::from(family);
            let loc = HSTRING::from("en-us");
            let weight = if bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    &fam,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    &loc,
                )
                .ok()?;
            let _ = fmt.SetReadingDirection(DWRITE_READING_DIRECTION_LEFT_TO_RIGHT);
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            let _ = fmt.SetTextAlignment(match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(if vcenter {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            });
            if !wrap {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
            }
            self.formats.insert(key, fmt.clone());
            Some(fmt)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        col: Rgba,
        bold: bool,
        align: TextAlign,
        vcenter: bool,
    ) {
        self.draw_text_family("Segoe UI", text, x, y, w, h, size, col, bold, align, vcenter, false);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_mono(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        col: Rgba,
        align: TextAlign,
        vcenter: bool,
    ) {
        self.draw_text_family(
            "Cascadia Mono",
            text,
            x,
            y,
            w,
            h,
            size,
            col,
            false,
            align,
            vcenter,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        col: Rgba,
        bold: bool,
        align: TextAlign,
    ) {
        self.draw_text_family("Segoe UI", text, x, y, w, h, size, col, bold, align, false, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_family(
        &mut self,
        family: &'static str,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        col: Rgba,
        bold: bool,
        align: TextAlign,
        vcenter: bool,
        wrap: bool,
    ) {
        if w <= 1.0 || h <= 1.0 || text.is_empty() || col.a == 0 {
            return;
        }
        let Some(fmt) = self.format(family, size, bold, align, vcenter, wrap) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawText(
                &wide,
                &fmt,
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn measure_text_w(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        self.measure_family("Segoe UI", text, size, bold)
    }

    fn measure_family(&mut self, family: &'static str, text: &str, size: f32, bold: bool) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let Some(fmt) = self.format(family, size, bold, TextAlign::Left, false, false) else {
            return text.chars().count() as f32 * size * 0.55;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let Ok(layout): Result<IDWriteTextLayout, _> =
                self.dwrite.CreateTextLayout(&wide, &fmt, 4096.0, 200.0)
            else {
                return text.chars().count() as f32 * size * 0.55;
            };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                m.widthIncludingTrailingWhitespace
            } else {
                text.chars().count() as f32 * size * 0.55
            }
        }
    }

    /// Creates a Direct2D bitmap from premultiplied 32-bit BGRA bytes preserving full alpha transparency.
    pub fn create_pbgra_bitmap(&self, w: u32, h: u32, pbgra: &[u8]) -> Option<ID2D1Bitmap> {
        let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if pbgra.len() < expected || w == 0 || h == 0 {
            return None;
        }
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            ID2D1RenderTarget::CreateBitmap(
                &self.rt,
                D2D_SIZE_U { width: w, height: h },
                Some(pbgra.as_ptr() as *const _),
                w * 4,
                &props,
            )
            .ok()
        }
    }

    /// Creates a Direct2D bitmap directly from top-down 32-bit BGRA bytes (sets opaque alpha).
    pub fn create_bgra_bitmap(&self, w: u32, h: u32, bgra: &[u8]) -> Option<ID2D1Bitmap> {
        let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if bgra.len() < expected || w == 0 || h == 0 {
            return None;
        }
        let mut premul = bgra[..expected].to_vec();
        for px in premul.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            ID2D1RenderTarget::CreateBitmap(
                &self.rt,
                D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                Some(premul.as_ptr() as *const _),
                w * 4,
                &props,
            )
            .ok()
        }
    }

    /// Decodes JPEG/PNG bytes via WIC into a Direct2D bitmap capped at max_w x max_h.
    pub fn decode_bitmap(&self, bytes: &[u8], max_w: u32, max_h: u32) -> Option<ID2D1Bitmap> {
        let wic = self.wic.as_ref()?;
        if bytes.is_empty() {
            return None;
        }
        unsafe {
            let stream = wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let mut iw = 0u32;
            let mut ih = 0u32;
            frame.GetSize(&mut iw, &mut ih).ok()?;
            if iw == 0 || ih == 0 {
                return None;
            }
            // Convert to 32bppPBGRA BEFORE scaling so paletted/indexed PNG favicons decode reliably.
            let conv_src = wic.CreateFormatConverter().ok()?;
            conv_src
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
            let scale = (max_w as f32 / iw as f32)
                .min(max_h as f32 / ih as f32)
                .min(1.0);
            let tw = ((iw as f32 * scale).round() as u32).max(1);
            let th = ((ih as f32 * scale).round() as u32).max(1);
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&conv_src, tw, th, WICBitmapInterpolationModeFant)
                .ok()?;
            let conv = wic.CreateFormatConverter().ok()?;
            conv.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            let stride = tw * 4;
            let mut pixels = vec![0u8; (stride * th) as usize];
            conv.CopyPixels(std::ptr::null(), stride, &mut pixels).ok()?;
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            ID2D1RenderTarget::CreateBitmap(
                &self.rt,
                D2D_SIZE_U {
                    width: tw,
                    height: th,
                },
                Some(pixels.as_ptr() as *const _),
                stride,
                &props,
            )
            .ok()
        }
    }

    pub fn draw_bitmap(&self, bmp: &ID2D1Bitmap, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            ID2D1RenderTarget::DrawBitmap(
                &self.rt,
                bmp,
                Some(&D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                }),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }

    /// Draws a QR matrix with razor-sharp integer-snapped modules, zero overdraw, and >=4-module white quiet zone.
    pub fn draw_qr(&self, size: usize, bits: &[bool], x: f32, y: f32, box_sz: f32) {
        if size == 0 || bits.len() < size * size {
            return;
        }
        self.fill_rounded(x, y, box_sz, box_sz, 4.0, Rgba::rgb(255, 255, 255));

        let scale = unsafe {
            let mut m = Matrix3x2::default();
            self.rt.GetTransform(&mut m);
            m.M11
        };
        let (cell_px, pad_px, s) = qr_layout_px(size, box_sz, scale);
        let ox_px = (x * s).round() + pad_px;
        let oy_px = (y * s).round() + pad_px;
        let cell = cell_px / s;
        let ox = ox_px / s;
        let oy = oy_px / s;

        let dark = Rgba::rgb(0, 0, 0);
        unsafe {
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            self.brush.SetColor(&dark.d2d());
            for row in 0..size {
                let mut col = 0;
                while col < size {
                    if !bits[row * size + col] {
                        col += 1;
                        continue;
                    }
                    let start = col;
                    while col < size && bits[row * size + col] {
                        col += 1;
                    }
                    let left = ox + start as f32 * cell;
                    let top = oy + row as f32 * cell;
                    let right = ox + col as f32 * cell;
                    let bottom = oy + (row + 1) as f32 * cell;
                    self.rt.FillRectangle(
                        &D2D_RECT_F {
                            left,
                            top,
                            right,
                            bottom,
                        },
                        &self.brush,
                    );
                }
            }
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::qr_layout_px;

    #[test]
    fn qr_layout_preserves_crisp_integer_cells_and_four_module_quiet_zone() {
        // Screen Mirror QR (29x29 modules) in 188px box at 100% DPI -> 5px modules, 21.5->21px quiet zone (>= 20px = 4*5px)
        let (cell, pad, _) = qr_layout_px(29, 188.0, 1.0);
        assert_eq!(cell, 5.0);
        assert!(pad >= cell * 4.0);
        assert_eq!(cell.fract(), 0.0);

        // Screen Mirror QR (29x29 modules) in 222px box at 100% DPI -> exact 6px modules, 24px quiet zone (= 4.0*6px)
        let (cell2, pad2, _) = qr_layout_px(29, 222.0, 1.0);
        assert_eq!(cell2, 6.0);
        assert_eq!(pad2, 24.0);
        assert!(pad2 >= cell2 * 4.0);

        // Phone Link QR (37x37 modules) in 188px box at 100% DPI -> 4px modules, 20px quiet zone (>= 16px = 4*4px)
        let (cell_p, pad_p, _) = qr_layout_px(37, 188.0, 1.0);
        assert_eq!(cell_p, 4.0);
        assert!(pad_p >= cell_p * 4.0);
        assert_eq!(cell_p.fract(), 0.0);
    }
}
