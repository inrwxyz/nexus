//! WIC bitmap decoding, premultiplied BGRA upload, and integer-snapped QR rendering for `D2d`.

use super::D2d;
use crate::ui::theme::Rgba;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_ALIASED,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};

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
        let (cell, pad, _) = qr_layout_px(29, 188.0, 1.0);
        assert_eq!(cell, 5.0);
        assert!(pad >= cell * 4.0);
        assert_eq!(cell.fract(), 0.0);

        let (cell2, pad2, _) = qr_layout_px(29, 222.0, 1.0);
        assert_eq!(cell2, 6.0);
        assert_eq!(pad2, 24.0);
        assert!(pad2 >= cell2 * 4.0);

        let (cell_p, pad_p, _) = qr_layout_px(37, 188.0, 1.0);
        assert_eq!(cell_p, 4.0);
        assert!(pad_p >= cell_p * 4.0);
        assert_eq!(cell_p.fract(), 0.0);
    }
}
