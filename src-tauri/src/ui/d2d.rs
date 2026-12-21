//! Crisp Win32 Direct2D / DirectWrite / WIC rendering helper.

use crate::ui::theme::Rgba;
use std::collections::HashMap;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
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
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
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
    d2d_factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    wic: Option<IWICImagingFactory>,
    pub rt: ID2D1HwndRenderTarget,
    brush: ID2D1SolidColorBrush,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
}

impl D2d {
    pub fn new(hwnd: isize, w: u32, h: u32) -> Result<Self, String> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES::default();
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: HWND(hwnd as *mut _),
                pixelSize: D2D_SIZE_U {
                    width: w.max(1),
                    height: h.max(1),
                },
                ..Default::default()
            };
            let rt = d2d_factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)
                .map_err(|e| format!("CreateHwndRenderTarget: {e}"))?;
            let rt_base: ID2D1RenderTarget = rt.clone().into();
            let brush = rt_base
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
                rt,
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

    pub fn resize(&self, w: u32, h: u32) {
        unsafe {
            let _ = self.rt.Resize(&D2D_SIZE_U {
                width: w.max(1),
                height: h.max(1),
            });
        }
    }

    pub fn begin(&self, clear: Rgba) {
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&clear.d2d()));
        }
    }

    pub fn end(&self) -> bool {
        unsafe { self.rt.EndDraw(None, None).is_ok() }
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
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            for &(x, y) in &pts[1..] {
                sink.AddLine(D2D_POINT_2F { x, y });
            }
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
            self.rt
                .CreateBitmap(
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
            let scale = (max_w as f32 / iw as f32)
                .min(max_h as f32 / ih as f32)
                .min(1.0);
            let tw = ((iw as f32 * scale).round() as u32).max(1);
            let th = ((ih as f32 * scale).round() as u32).max(1);
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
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
            self.rt
                .CreateBitmap(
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
            self.rt.DrawBitmap(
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

    /// Draws a QR matrix directly with crisp square modules and white quiet zone.
    pub fn draw_qr(&self, size: usize, bits: &[bool], x: f32, y: f32, box_sz: f32) {
        if size == 0 || bits.len() < size * size {
            return;
        }
        self.fill_rounded(x, y, box_sz, box_sz, 2.0, Rgba::rgb(255, 255, 255));
        let quiet = 2.0;
        let total = size as f32 + quiet * 2.0;
        let cell = box_sz / total;
        let dark = Rgba::rgb(12, 12, 14);
        for row in 0..size {
            for col in 0..size {
                if bits[row * size + col] {
                    self.fill_rect(
                        x + (col as f32 + quiet) * cell,
                        y + (row as f32 + quiet) * cell,
                        cell + 0.15,
                        cell + 0.15,
                        dark,
                    );
                }
            }
        }
    }
}
