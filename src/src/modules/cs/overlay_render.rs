//! Direct2D rendering for the fullscreen Circle to Search overlay.

use super::{Hit, OverlayState, Rect, Tool};
use crate::ui::commands_data::TARGET_LANGS;
use crate::ui::d2d::TextAlign;
use crate::ui::theme::Rgba;

impl OverlayState {
    pub(super) fn render(&mut self) {
        self.hits.clear();
        let w = self.win_w;
        let h = self.win_h;
        let bg = Rgba::rgb(6, 6, 8);
        let accent = Rgba::rgb(0xE8, 0xC4, 0x84);
        let panel_bg = Rgba::rgba(10, 10, 14, 240);
        let panel_hov = Rgba::rgba(255, 255, 255, 28);
        let panel_act = accent.with_alpha(0.22);
        let line = Rgba::rgba(255, 255, 255, 28);
        let fg = Rgba::rgb(235, 237, 242);
        let dim = Rgba::rgb(154, 158, 168);

        self.d2d.set_scale(self.scale);
        self.d2d.begin(bg);

        if let Some(bmp) = &self.bg_bmp {
            self.d2d.draw_bitmap(bmp, 0.0, 0.0, w, h);
        }

        // Subtle scrim with transparent cutout around selection box
        let scrim = Rgba::rgba(4, 4, 8, if self.tr_lines.is_empty() { 118 } else { 42 });
        if let Some(b) = self.sel_box {
            self.d2d.fill_rect(0.0, 0.0, w, b.y, scrim);
            self.d2d.fill_rect(0.0, b.y + b.h, w, (h - (b.y + b.h)).max(0.0), scrim);
            self.d2d.fill_rect(0.0, b.y, b.x, b.h, scrim);
            self.d2d.fill_rect(b.x + b.w, b.y, (w - (b.x + b.w)).max(0.0), b.h, scrim);
            self.d2d.stroke_rounded(b.x, b.y, b.w, b.h, 2.0, accent, 1.8);
        } else {
            self.d2d.fill_rect(0.0, 0.0, w, h, scrim);
        }

        // Subtle edge frame indicating freeze mode
        self.d2d.stroke_rect(1.0, 1.0, w - 2.0, h - 2.0, accent.with_alpha(0.32), 2.0);

        // Live freehand lasso path
        if self.points.len() >= 2 {
            self.d2d.stroke_polyline(&self.points, accent, 2.2);
        }

        // In-place translated text overlays
        for tl in &self.tr_lines.clone() {
            let x = tl.x / self.scale;
            let y = tl.y / self.scale;
            let bw = (tl.width / self.scale).max(24.0);
            let bh = (tl.height / self.scale).max(16.0);
            let bgc = Rgba::from_hex(&tl.bg_color, Rgba::rgb(245, 245, 248));
            let fgc = Rgba::from_hex(&tl.fg_color, Rgba::rgb(15, 23, 42));
            let fs = (bh * 0.72).clamp(10.0, 22.0);
            let draw_w = bw.max(self.d2d.measure_text_w(&tl.translated_text, fs, false) + 4.0)
                .min((w - x - 4.0).max(bw));
            self.d2d.fill_rounded(x - 2.0, y - 2.0, draw_w + 4.0, bh + 4.0, 2.0, bgc);
            self.d2d.draw_text(
                &tl.translated_text,
                x,
                y - 1.0,
                draw_w + 2.0,
                bh + 2.0,
                fs,
                fgc,
                false,
                TextAlign::Left,
                true,
            );
        }

        self.render_tool_rail(w, h, accent, panel_bg, panel_hov, panel_act, line, fg, dim);
        self.render_ask_bar(w, h, accent, panel_bg, panel_hov, panel_act, line, fg);
        self.render_ocr_card(w, h, accent, panel_bg, panel_hov, panel_act, line, fg, dim);

        // Status chip or transient toast
        if let Some(msg) = self.toast.as_ref().or(self.status_chip.as_ref()) {
            let tw = (self.d2d.measure_text_w(msg, 12.0, false) + 28.0).clamp(110.0, 460.0);
            let tx = (w - tw) * 0.5;
            let ty = h - 48.0;
            self.d2d.fill_rounded(tx, ty, tw, 30.0, 2.0, panel_bg);
            self.d2d.stroke_rounded(tx, ty, tw, 30.0, 2.0, accent.with_alpha(0.45), 1.0);
            self.d2d.draw_text(msg, tx, ty, tw, 30.0, 12.0, fg, false, TextAlign::Center, true);
        }

        let _ = self.d2d.end();
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tool_rail(
        &mut self,
        w: f32,
        h: f32,
        accent: Rgba,
        panel_bg: Rgba,
        panel_hov: Rgba,
        panel_act: Rgba,
        line: Rgba,
        fg: Rgba,
        dim: Rgba,
    ) {
        let rw = 44.0;
        let rh = 228.0;
        let rx = self.rail_x.clamp(8.0, (w - rw - 8.0).max(8.0));
        let ry = self.rail_y.clamp(8.0, (h - rh - 8.0).max(8.0));
        self.rail_x = rx;
        self.rail_y = ry;
        self.d2d.fill_rounded(rx, ry, rw, rh, 4.0, panel_bg);
        self.d2d.stroke_rounded(rx, ry, rw, rh, 4.0, line, 1.0);

        let grip_r = Rect::new(rx, ry, rw, 22.0);
        for gx in [rx + 15.0, rx + 22.0, rx + 29.0] {
            self.d2d.fill_circle(gx, ry + 8.0, 1.2, dim);
            self.d2d.fill_circle(gx, ry + 13.0, 1.2, dim);
        }
        self.hits.push((grip_r, Hit::RailGrip));

        let items = [
            (0, Tool::Lasso == self.tool, Hit::ToolLasso, "lens"),
            (1, Tool::Translate == self.tool, Hit::ToolTranslate, "tr"),
            (2, false, Hit::ToolMusic, "music"),
            (3, Tool::Ocr == self.tool, Hit::ToolOcr, "ocr"),
            (4, false, Hit::Close, "close"),
        ];
        for (idx, active, hit, kind) in items {
            let extra = if idx == 4 { 10.0 } else { 0.0 };
            let br = Rect::new(rx + 5.0, ry + 26.0 + idx as f32 * 37.0 + extra, 34.0, 32.0);
            let hov = br.contains(self.mx, self.my);
            if idx == 4 {
                self.d2d.draw_line(rx + 9.0, br.y - 5.0, rx + rw - 9.0, br.y - 5.0, line, 1.0);
            }
            if active {
                self.d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, panel_act);
            } else if hov {
                self.d2d.fill_rounded(
                    br.x,
                    br.y,
                    br.w,
                    br.h,
                    2.0,
                    if idx == 4 {
                        Rgba::rgba(196, 48, 48, 210)
                    } else {
                        panel_hov
                    },
                );
            }
            let ic = if active { accent } else { fg };
            let cx = br.x + br.w * 0.5;
            let cy = br.y + br.h * 0.5;
            match kind {
                "lens" => {
                    self.d2d.stroke_circle(cx - 1.5, cy - 1.5, 6.0, ic, 1.7);
                    self.d2d.draw_line(cx + 2.8, cy + 2.8, cx + 7.2, cy + 7.2, ic, 1.8);
                }
                "tr" => {
                    self.d2d.draw_text("文A", br.x, br.y, br.w, br.h, 11.5, ic, true, TextAlign::Center, true);
                }
                "music" => {
                    self.d2d.draw_line(cx - 2.0, cy + 5.0, cx - 2.0, cy - 6.0, ic, 1.6);
                    self.d2d.draw_line(cx - 2.0, cy - 6.0, cx + 5.5, cy - 8.0, ic, 1.6);
                    self.d2d.draw_line(cx + 5.5, cy - 8.0, cx + 5.5, cy + 3.0, ic, 1.6);
                    self.d2d.fill_circle(cx - 4.0, cy + 5.5, 2.5, ic);
                    self.d2d.fill_circle(cx + 3.5, cy + 3.5, 2.5, ic);
                }
                "ocr" => {
                    self.d2d.draw_text("[T]", br.x, br.y, br.w, br.h, 11.5, ic, true, TextAlign::Center, true);
                }
                _ => {
                    self.d2d.draw_line(cx - 5.0, cy - 5.0, cx + 5.0, cy + 5.0, ic, 1.7);
                    self.d2d.draw_line(cx + 5.0, cy - 5.0, cx - 5.0, cy + 5.0, ic, 1.7);
                }
            }
            self.hits.push((br, hit));
        }

        // Language pill next to Translate tool
        if self.tool == Tool::Translate {
            let py = ry + 63.0;
            let pw = 166.0;
            let px = if rx > pw + 18.0 { rx - pw - 8.0 } else { rx + rw + 8.0 };
            self.d2d.fill_rounded(px, py, pw, 30.0, 2.0, panel_bg);
            self.d2d.stroke_rounded(px, py, pw, 30.0, 2.0, line, 1.0);
            let lang_r = Rect::new(px + 2.0, py + 2.0, 58.0, 26.0);
            if lang_r.contains(self.mx, self.my) || self.lang_menu_open {
                self.d2d.fill_rounded(
                    lang_r.x,
                    lang_r.y,
                    lang_r.w,
                    lang_r.h,
                    2.0,
                    if self.lang_menu_open { panel_act } else { panel_hov },
                );
            }
            let code = self.target_lang.to_ascii_uppercase();
            self.d2d.draw_text(&format!("{code} ▾"), lang_r.x, lang_r.y, lang_r.w, lang_r.h, 11.0, accent, true, TextAlign::Center, true);
            self.hits.push((lang_r, Hit::LangToggle));

            let web_r = Rect::new(px + 62.0, py + 2.0, 102.0, 26.0);
            if web_r.contains(self.mx, self.my) {
                self.d2d.fill_rounded(web_r.x, web_r.y, web_r.w, web_r.h, 2.0, panel_hov);
            }
            self.d2d.draw_text("G-Translate ↗", web_r.x, web_r.y, web_r.w, web_r.h, 11.0, fg, false, TextAlign::Center, true);
            self.hits.push((web_r, Hit::GTranslateWeb));

            if self.lang_menu_open {
                let row_h = 24.0;
                let mw = 132.0;
                let mh = TARGET_LANGS.len() as f32 * row_h + 8.0;
                let mx = px.clamp(8.0, (w - mw - 8.0).max(8.0));
                let my = if py + 34.0 + mh <= h - 8.0 {
                    py + 34.0
                } else {
                    (py - mh - 4.0).max(8.0)
                };
                self.d2d.fill_rounded(mx, my, mw, mh, 3.0, Rgba::rgba(14, 15, 20, 250));
                self.d2d.stroke_rounded(mx, my, mw, mh, 3.0, accent.with_alpha(0.32), 1.0);
                for (i, &(lang_code, lang_name)) in TARGET_LANGS.iter().enumerate() {
                    let ir = Rect::new(mx + 4.0, my + 4.0 + i as f32 * row_h, mw - 8.0, row_h);
                    let selected = self.target_lang == lang_code;
                    let hov = ir.contains(self.mx, self.my);
                    if selected {
                        self.d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, panel_act);
                    } else if hov {
                        self.d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, panel_hov);
                    }
                    self.d2d.draw_text(
                        lang_name,
                        ir.x + 8.0,
                        ir.y,
                        ir.w - 24.0,
                        ir.h,
                        11.2,
                        if selected { accent } else { fg },
                        selected,
                        TextAlign::Left,
                        true,
                    );
                    if selected {
                        self.d2d.draw_text("✓", ir.x + ir.w - 18.0, ir.y, 14.0, ir.h, 11.0, accent, true, TextAlign::Center, true);
                    }
                    self.hits.push((ir, Hit::LangSelect(lang_code)));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_ask_bar(
        &mut self,
        w: f32,
        h: f32,
        accent: Rgba,
        panel_bg: Rgba,
        panel_hov: Rgba,
        panel_act: Rgba,
        line: Rgba,
        fg: Rgba,
    ) {
        if !self.show_ask {
            return;
        }
        let Some(b) = self.sel_box else {
            return;
        };
        let bw = 372.0;
        let bh = 34.0;
        let bx = (b.x + (b.w - bw) * 0.5).clamp(12.0, (w - bw - 12.0).max(12.0));
        let by = if b.y + b.h + bh + 18.0 < h {
            b.y + b.h + 10.0
        } else {
            (b.y - bh - 10.0).max(12.0)
        };
        self.d2d.fill_rounded(bx, by, bw, bh, 2.0, panel_bg);
        self.d2d.stroke_rounded(bx, by, bw, bh, 2.0, line, 1.0);
        let btns = [
            (86.0, "Google Lens", Hit::AskLens, true),
            (74.0, "Copy Text", Hit::AskOcr, false),
            (74.0, "Translate", Hit::AskTranslate, false),
            (96.0, "G-Translate ↗", Hit::AskGTranslate, false),
            (30.0, "×", Hit::AskRedraw, false),
        ];
        let mut cx = bx + 4.0;
        for (iw, label, hit, primary) in btns {
            let r = Rect::new(cx, by + 4.0, iw, 26.0);
            let hov = r.contains(self.mx, self.my);
            if primary {
                self.d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if hov { accent.with_alpha(0.30) } else { panel_act });
            } else if hov {
                self.d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, panel_hov);
            }
            self.d2d.draw_text(label, r.x, r.y, r.w, r.h, 11.5, if primary { accent } else { fg }, primary, TextAlign::Center, true);
            self.hits.push((r, hit));
            cx += iw + 2.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_ocr_card(
        &mut self,
        w: f32,
        h: f32,
        accent: Rgba,
        panel_bg: Rgba,
        panel_hov: Rgba,
        panel_act: Rgba,
        line: Rgba,
        fg: Rgba,
        dim: Rgba,
    ) {
        if !self.show_ocr_card {
            return;
        }
        let cw = 360.0_f32.min(w - 24.0);
        let ch = 220.0_f32.min(h - 24.0);
        let (cx, cy) = match self.sel_box {
            Some(b) => (
                b.x.clamp(12.0, (w - cw - 12.0).max(12.0)),
                if b.y + b.h + ch + 18.0 < h {
                    b.y + b.h + 10.0
                } else {
                    (b.y - ch - 10.0).max(12.0)
                },
            ),
            None => ((w - cw) * 0.5, (h - ch) * 0.5),
        };
        self.d2d.fill_rounded(cx, cy, cw, ch, 2.0, panel_bg);
        self.d2d.stroke_rounded(cx, cy, cw, ch, 2.0, line, 1.0);
        self.d2d.draw_text("Offline OCR", cx + 14.0, cy + 10.0, 140.0, 22.0, 12.5, accent, true, TextAlign::Left, true);
        if let Some(b) = self.sel_box {
            let sz = format!("{} × {}", (b.w * self.scale).round() as u32, (b.h * self.scale).round() as u32);
            self.d2d.draw_mono(&sz, cx + cw - 124.0, cy + 10.0, 110.0, 22.0, 10.5, dim, TextAlign::Right, true);
        }
        self.d2d.fill_rounded(cx + 12.0, cy + 38.0, cw - 24.0, ch - 88.0, 2.0, Rgba::rgba(255, 255, 255, 10));
        let display = if self.ocr_text.trim().is_empty() && !self.ocr_busy {
            "No text detected in this area."
        } else {
            &self.ocr_text
        };
        self.d2d.draw_wrapped_text(
            display,
            cx + 20.0,
            cy + 46.0,
            cw - 40.0,
            ch - 104.0,
            12.0,
            if self.ocr_busy { dim } else { fg },
            false,
            TextAlign::Left,
        );
        let by = cy + ch - 40.0;
        let btns = [
            (cx + 12.0, 74.0, "Copy", Hit::OcrCopy, true),
            (cx + 94.0, 96.0, "Search Web", Hit::OcrSearch, false),
            (cx + cw - 84.0, 72.0, "Redraw", Hit::OcrRedraw, false),
        ];
        for (bx, bw, label, hit, primary) in btns {
            let r = Rect::new(bx, by, bw, 28.0);
            let hov = r.contains(self.mx, self.my);
            self.d2d.fill_rounded(
                r.x,
                r.y,
                r.w,
                r.h,
                2.0,
                if primary {
                    if hov { accent.with_alpha(0.32) } else { panel_act }
                } else if hov {
                    panel_hov
                } else {
                    Rgba::rgba(255, 255, 255, 14)
                },
            );
            self.d2d.draw_text(label, r.x, r.y, r.w, r.h, 11.5, if primary { accent } else { fg }, primary, TextAlign::Center, true);
            self.hits.push((r, hit));
        }
    }
}
