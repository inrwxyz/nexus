//! DirectWrite text format caching, drawing, and layout measurement helpers for `D2d`.

use super::{D2d, FormatKey, TextAlign};
use crate::ui::theme::Rgba;
use windows::core::HSTRING;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, IDWriteTextLayout, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};

impl D2d {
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
}
