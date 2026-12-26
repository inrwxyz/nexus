//! Shared flat matte Direct2D widgets, icons, switches, and segmented controls.

use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{HitAction, Rect, UiState};
use crate::ui::theme::{Rgba, Theme};

#[derive(Clone, Copy)]
pub(super) enum BtnStyle {
    Neutral,
    Accent,
    Danger,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_gradient_ring(d2d: &D2d, t: &Theme, cx: f32, cy: f32, r: f32, pct: u32, spin_off: f32, sw: f32) {
    let segs = ((pct.min(100) as f32 / 100.0) * 32.0).ceil().max(1.0) as usize;
    let total_sweep = (pct.min(100) as f32 / 100.0) * std::f32::consts::TAU;
    let step = total_sweep / segs as f32;
    let base_a = -std::f32::consts::FRAC_PI_2 + spin_off;
    for i in 0..segs {
        let f = i as f32 / (segs.max(1) as f32);
        let col = t.ring_s1.blend(t.ring_s2, f);
        let a0 = base_a + i as f32 * step;
        let a1 = a0 + step + 0.025;
        let sx = cx + a0.cos() * r;
        let sy = cy + a0.sin() * r;
        let ex = cx + a1.cos() * r;
        let ey = cy + a1.sin() * r;
        d2d.stroke_arc((sx, sy), (ex, ey), r, r, false, true, col, sw);
    }
}

pub(super) fn draw_ui_icon(d2d: &mut D2d, st: &mut UiState, id: &str, cx: f32, cy: f32, sz: f32) {
    if !st.ui_icon_bmps.contains_key(id) {
        let bmp = crate::modules::app_icons::decode_embedded_icon(d2d, id, 48);
        st.ui_icon_bmps.insert(id.to_string(), bmp);
    }
    if let Some(Some(bmp)) = st.ui_icon_bmps.get(id) {
        d2d.draw_bitmap(bmp, (cx - sz * 0.5).round(), (cy - sz * 0.5).round(), sz, sz);
    } else {
        draw_small_icon(d2d, id, cx, cy, st.theme.accent);
    }
}

pub(super) fn draw_icon_button(d2d: &mut D2d, st: &mut UiState, r: Rect, icon: &str, label: &str, action: HitAction) {
    let t = st.theme.clone();
    let hov = st.is_hovered(r);
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if hov { t.ctrl_hover } else { t.ctrl_bg });
    if t.ctrl_border.a > 0 {
        d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.ctrl_border, 1.0);
    }
    if crate::modules::app_icons::embedded_icon_png(icon).is_some() {
        draw_ui_icon(d2d, st, icon, r.x + 15.0, r.y + r.h * 0.5, 16.0);
    } else {
        draw_small_icon(d2d, icon, r.x + 14.0, r.y + r.h * 0.5, t.accent);
    }
    d2d.draw_text(label, r.x + 26.0, r.y, r.w - 32.0, r.h, 11.2, t.text_bright, false, TextAlign::Center, true);
    st.push_hit(r, action);
}

pub(super) fn draw_small_icon(d2d: &mut D2d, kind: &str, cx: f32, cy: f32, col: Rgba) {
    let sw = 1.35;
    match kind {
        "rocket" => {
            // Sleek rocket silhouette matching the solid Boost button
            d2d.stroke_polyline(
                &[(cx - 3.6, cy + 3.6), (cx - 0.8, cy + 0.8), (cx + 2.6, cy - 2.6), (cx + 5.0, cy - 5.0)],
                col,
                1.45,
            );
            d2d.stroke_polyline(
                &[(cx + 5.0, cy - 5.0), (cx + 0.8, cy - 4.0), (cx - 3.6, cy + 0.4), (cx - 1.2, cy + 2.8), (cx + 3.2, cy - 1.6), (cx + 5.0, cy - 5.0)],
                col,
                1.35,
            );
            d2d.draw_line(cx - 5.2, cy + 1.2, cx - 3.0, cy + 0.6, col, 1.25);
            d2d.draw_line(cx - 1.2, cy + 5.2, cx - 0.6, cy + 3.0, col, 1.25);
            d2d.draw_line(cx - 4.8, cy + 4.8, cx - 2.8, cy + 2.8, col, 1.35);
            d2d.fill_circle(cx + 1.1, cy - 1.5, 0.9, col);
        }
        "sparkles" => {
            // Crisp dual 4-point sparkle icon matching the solid Clean button
            d2d.stroke_polyline(
                &[
                    (cx - 1.4, cy - 5.6), (cx - 0.1, cy - 1.5), (cx + 3.8, cy - 0.2),
                    (cx - 0.1, cy + 1.1), (cx - 1.4, cy + 5.2), (cx - 2.7, cy + 1.1),
                    (cx - 6.6, cy - 0.2), (cx - 2.7, cy - 1.5), (cx - 1.4, cy - 5.6),
                ],
                col,
                1.3,
            );
            d2d.draw_line(cx + 4.4, cy + 1.6, cx + 4.4, cy + 5.4, col, 1.3);
            d2d.draw_line(cx + 2.5, cy + 3.5, cx + 6.3, cy + 3.5, col, 1.3);
        }
        "bolt" => {
            d2d.stroke_polyline(
                &[(cx + 1.4, cy - 5.6), (cx - 3.6, cy + 0.6), (cx + 0.2, cy + 0.6), (cx - 1.4, cy + 5.6), (cx + 3.6, cy - 0.6), (cx - 0.2, cy - 0.6), (cx + 1.4, cy - 5.6)],
                col,
                sw,
            );
        }
        "trash" => {
            d2d.draw_line(cx - 4.8, cy - 3.2, cx + 4.8, cy - 3.2, col, sw);
            d2d.stroke_polyline(&[(cx - 2.0, cy - 3.2), (cx - 2.0, cy - 5.0), (cx + 2.0, cy - 5.0), (cx + 2.0, cy - 3.2)], col, sw);
            d2d.stroke_polyline(&[(cx - 3.6, cy - 3.2), (cx - 2.9, cy + 5.0), (cx + 2.9, cy + 5.0), (cx + 3.6, cy - 3.2)], col, sw);
        }
        "broom" => {
            d2d.draw_line(cx - 4.6, cy + 4.4, cx + 3.6, cy - 3.8, col, sw);
            d2d.stroke_polyline(&[(cx + 0.6, cy - 5.2), (cx + 5.0, cy - 0.8), (cx + 2.2, cy + 2.0), (cx - 2.2, cy - 2.4), (cx + 0.6, cy - 5.2)], col, sw);
            d2d.draw_line(cx - 5.0, cy + 1.4, cx - 1.6, cy + 4.8, col, sw);
        }
        "drive" => {
            d2d.stroke_rounded(cx - 5.8, cy - 3.6, 11.6, 7.2, 1.3, col, sw);
            d2d.draw_line(cx - 3.4, cy, cx + 1.6, cy, col, sw);
            d2d.fill_circle(cx + 3.4, cy, 0.9, col);
        }
        "check" => {
            d2d.stroke_polyline(&[(cx - 4.4, cy + 0.4), (cx - 1.2, cy + 3.6), (cx + 4.8, cy - 3.2)], col, 1.55);
        }
        "cts" => {
            let o = 5.2;
            let l = 2.3;
            d2d.stroke_polyline(&[(cx - o, cy - o + l), (cx - o, cy - o), (cx - o + l, cy - o)], col, sw);
            d2d.stroke_polyline(&[(cx + o - l, cy - o), (cx + o, cy - o), (cx + o, cy - o + l)], col, sw);
            d2d.stroke_polyline(&[(cx - o, cy + o - l), (cx - o, cy + o), (cx - o + l, cy + o)], col, sw);
            d2d.stroke_polyline(&[(cx + o - l, cy + o), (cx + o, cy + o), (cx + o, cy + o - l)], col, sw);
            d2d.stroke_circle(cx - 0.6, cy - 0.6, 2.2, col, sw);
            d2d.draw_line(cx + 1.0, cy + 1.0, cx + 2.6, cy + 2.6, col, sw);
        }
        "bing" => {
            d2d.draw_text("文A", cx - 10.0, cy - 8.0, 20.0, 16.0, 9.6, col, true, TextAlign::Center, true);
        }
        "calc" => {
            d2d.stroke_rounded(cx - 4.4, cy - 5.6, 8.8, 11.2, 1.2, col, sw);
            d2d.draw_line(cx - 2.4, cy - 2.8, cx + 2.4, cy - 2.8, col, sw);
            d2d.fill_circle(cx - 1.9, cy + 0.5, 0.8, col);
            d2d.fill_circle(cx + 1.9, cy + 0.5, 0.8, col);
            d2d.fill_circle(cx - 1.9, cy + 3.2, 0.8, col);
            d2d.fill_circle(cx + 1.9, cy + 3.2, 0.8, col);
        }
        "shots" => {
            d2d.stroke_rounded(cx - 5.6, cy - 4.0, 11.2, 8.0, 1.2, col, sw);
            d2d.stroke_circle(cx, cy, 2.1, col, sw);
        }
        "snip" => {
            d2d.stroke_circle(cx - 3.2, cy - 2.8, 1.7, col, sw);
            d2d.stroke_circle(cx - 3.2, cy + 2.8, 1.7, col, sw);
            d2d.draw_line(cx - 1.6, cy - 1.8, cx + 5.2, cy + 3.4, col, sw);
            d2d.draw_line(cx - 1.6, cy + 1.8, cx + 5.2, cy - 3.4, col, sw);
        }
        "notepad" => {
            d2d.stroke_rounded(cx - 4.4, cy - 5.6, 8.8, 11.2, 1.1, col, sw);
            d2d.draw_line(cx - 2.4, cy - 2.4, cx + 2.4, cy - 2.4, col, sw);
            d2d.draw_line(cx - 2.4, cy + 0.4, cx + 2.4, cy + 0.4, col, sw);
            d2d.draw_line(cx - 2.4, cy + 3.2, cx + 1.0, cy + 3.2, col, sw);
        }
        "recorder" => {
            d2d.stroke_rounded(cx - 2.0, cy - 5.2, 4.0, 6.8, 2.0, col, sw);
            d2d.stroke_arc((cx - 4.2, cy - 0.6), (cx + 4.2, cy - 0.6), 4.2, 4.2, false, false, col, sw);
            d2d.draw_line(cx, cy + 3.6, cx, cy + 5.6, col, sw);
        }
        "calendar" => {
            d2d.stroke_rounded(cx - 5.0, cy - 4.4, 10.0, 9.4, 1.2, col, sw);
            d2d.draw_line(cx - 5.0, cy - 1.6, cx + 5.0, cy - 1.6, col, sw);
            d2d.draw_line(cx - 2.4, cy - 5.8, cx - 2.4, cy - 3.6, col, sw);
            d2d.draw_line(cx + 2.4, cy - 5.8, cx + 2.4, cy - 3.6, col, sw);
            d2d.fill_circle(cx - 2.0, cy + 1.5, 0.9, col);
            d2d.fill_circle(cx + 1.8, cy + 1.5, 0.9, col);
        }
        _ => {
            d2d.stroke_polyline(
                &[(cx - 5.6, cy), (cx - 2.8, cy), (cx - 1.1, cy - 4.6), (cx + 1.2, cy + 4.4), (cx + 2.8, cy), (cx + 5.6, cy)],
                col,
                sw,
            );
        }
    }
}

pub(super) fn draw_button(d2d: &mut D2d, st: &mut UiState, r: Rect, label: &str, style: BtnStyle, action: HitAction) {
    let t = &st.theme;
    let hov = st.is_hovered(r);
    let (bg, fg, bdr) = match style {
        BtnStyle::Neutral => (if hov { t.ctrl_hover } else { t.ctrl_bg }, t.text_bright, t.ctrl_border),
        BtnStyle::Accent => (if hov { t.btn_accent_hover() } else { t.btn_accent_bg() }, t.accent, t.accent.with_alpha(0.16)),
        BtnStyle::Danger => (if hov { t.btn_danger_hover() } else { t.btn_danger_bg() }, t.danger, t.danger.with_alpha(0.22)),
    };
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, bg);
    if bdr.a > 0 {
        d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, bdr, 1.0);
    }
    d2d.draw_text(label, r.x + 4.0, r.y, r.w - 8.0, r.h, 11.8, fg, false, TextAlign::Center, true);
    st.push_hit(r, action);
}

pub(super) fn draw_input(d2d: &mut D2d, st: &mut UiState, r: Rect, value: &str, placeholder: &str, focused: bool, action: HitAction) {
    let t = &st.theme;
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if focused { t.ctrl_hover } else { t.ctrl_bg });
    d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, if focused { t.focus_line } else { t.divider }, 1.0);
    let show = if value.is_empty() { placeholder } else { value };
    let col = if value.is_empty() { t.text_dim } else { t.text_bright };
    d2d.draw_text(show, r.x + 8.0, r.y, r.w - 16.0, r.h, 12.0, col, false, TextAlign::Left, true);
    if focused {
        let tw = if value.is_empty() { 0.0 } else { d2d.measure_text_w(value, 12.0, false) };
        let cx = (r.x + 8.0 + tw + 1.5).min(r.x + r.w - 6.0);
        d2d.draw_line(cx, r.y + 5.5, cx, r.y + r.h - 5.5, t.accent, 1.2);
    }
    if let HitAction::FocusInput(kind) = action.clone() {
        st.input_rects.push((r, kind));
    }
    st.push_hit(r, action);
}

pub(super) fn draw_section_label(d2d: &mut D2d, t: &Theme, x: f32, y: f32, label: &str) -> f32 {
    d2d.draw_text(label, x, y, 360.0, 20.0, 11.8, t.text_dim, true, TextAlign::Left, true);
    y + 24.0
}

pub(super) fn draw_row_shell(d2d: &mut D2d, st: &UiState, x: f32, y: f32, w: f32, h: f32, highlight: bool) -> f32 {
    let r = Rect::new(x - 10.0, y, w + 20.0, h);
    d2d.fill_rect(r.x, r.y, r.w, r.h, st.theme.surface_bg);
    if highlight {
        d2d.fill_rect(r.x, r.y, r.w, r.h, st.theme.row_active);
    } else if st.is_hovered(r) {
        d2d.fill_rect(r.x, r.y, r.w, r.h, st.theme.row_hover);
    }
    d2d.draw_line(r.x, r.y + r.h - 0.5, r.x + r.w, r.y + r.h - 0.5, st.theme.divider, 1.0);
    y + h
}

pub(super) fn draw_switch(d2d: &D2d, t: &Theme, r: Rect, on: bool) {
    d2d.fill_rounded(r.x, r.y, r.w, r.h, r.h * 0.5, if on { t.sw_on_track() } else { t.sw_off });
    let pad = 2.0;
    let kh = (r.h - pad * 2.0).max(6.0);
    let kx = if on { r.x + r.w - kh - pad } else { r.x + pad };
    d2d.fill_rounded(kx, r.y + pad, kh, kh, kh * 0.5, if on { t.sw_knob_on } else { t.sw_knob_off });
}

/// Subordinate micro pill switch (22x11px) used for compact secondary toggles like Auto-hide.
pub(super) fn draw_micro_switch(d2d: &D2d, t: &Theme, r: Rect, on: bool) {
    let track = if on { Rgba::rgb(14, 165, 233) } else { t.sw_off };
    d2d.fill_rounded(r.x, r.y, r.w, r.h, r.h * 0.5, track);
    let pad = 1.5;
    let kh = (r.h - pad * 2.0).max(6.0);
    let kx = if on { r.x + r.w - kh - pad } else { r.x + pad };
    d2d.fill_rounded(kx, r.y + pad, kh, kh, kh * 0.5, Rgba::rgb(255, 255, 255));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_switch_row(
    d2d: &mut D2d,
    st: &mut UiState,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    sub: Option<&str>,
    on: bool,
    highlight: bool,
    action: HitAction,
) -> f32 {
    let t = st.theme.clone();
    let h = if sub.is_some() { 46.0 } else { 40.0 };
    let r = Rect::new(x - 10.0, y, w + 20.0, h);
    d2d.fill_rect(r.x, r.y, r.w, r.h, t.surface_bg);
    if highlight {
        d2d.fill_rect(r.x, r.y, r.w, r.h, t.row_active);
    } else if st.is_hovered(r) {
        d2d.fill_rect(r.x, r.y, r.w, r.h, t.row_hover);
    }
    d2d.draw_line(r.x, r.y + r.h - 0.5, r.x + r.w, r.y + r.h - 0.5, t.divider, 1.0);
    if let Some(s) = sub {
        d2d.draw_text(label, x, y + 5.0, w - 56.0, 19.0, 12.5, t.text_bright, false, TextAlign::Left, true);
        d2d.draw_text(s, x, y + 23.0, w - 56.0, 17.0, 11.5, t.text_dim, false, TextAlign::Left, true);
    } else {
        d2d.draw_text(label, x, y, w - 56.0, h, 12.5, t.text_bright, false, TextAlign::Left, true);
    }
    let sw = Rect::new(x + w - 32.0, y + (h - 16.0) * 0.5, 32.0, 16.0);
    draw_switch(d2d, &t, sw, on);
    st.push_hit(r, action);
    y + h
}

pub(super) fn draw_segmented_str<F>(
    d2d: &mut D2d,
    st: &mut UiState,
    r: Rect,
    opts: &[(&'static str, &'static str)],
    current: &str,
    make_action: F,
) where
    F: Fn(&'static str) -> HitAction,
{
    let t = st.theme.clone();
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.seg_bg);
    d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.divider, 1.0);
    let pad = 2.0;
    let gap = 2.0;
    let iw = ((r.w - pad * 2.0) - gap * (opts.len().saturating_sub(1) as f32)) / opts.len().max(1) as f32;
    let mut cx = r.x + pad;
    for &(val, lbl) in opts {
        let ir = Rect::new(cx, r.y + pad, iw, r.h - pad * 2.0);
        let active = current == val;
        let hov = st.is_hovered(ir);
        if active {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.ctrl_active);
            if t.is_light {
                d2d.stroke_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.divider, 1.0);
            }
        } else if hov {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.row_hover);
        }
        let col = if active { t.accent } else if hov { t.text_bright } else { t.text_dim };
        d2d.draw_text(lbl, ir.x + 2.0, ir.y, ir.w - 4.0, ir.h, 11.4, col, active, TextAlign::Center, true);
        st.push_hit(ir, make_action(val));
        cx += iw + gap;
    }
}

pub(super) fn draw_segmented_u16<F>(
    d2d: &mut D2d,
    st: &mut UiState,
    r: Rect,
    opts: &[(u16, &'static str)],
    current: u16,
    make_action: F,
) where
    F: Fn(u16) -> HitAction,
{
    let t = st.theme.clone();
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.seg_bg);
    d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.divider, 1.0);
    let pad = 2.0;
    let gap = 2.0;
    let iw = ((r.w - pad * 2.0) - gap * (opts.len().saturating_sub(1) as f32)) / opts.len().max(1) as f32;
    let mut cx = r.x + pad;
    for &(val, lbl) in opts {
        let ir = Rect::new(cx, r.y + pad, iw, r.h - pad * 2.0);
        let active = current == val;
        let hov = st.is_hovered(ir);
        if active {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.ctrl_active);
            if t.is_light {
                d2d.stroke_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.divider, 1.0);
            }
        } else if hov {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.row_hover);
        }
        let col = if active { t.accent } else if hov { t.text_bright } else { t.text_dim };
        d2d.draw_text(lbl, ir.x + 2.0, ir.y, ir.w - 4.0, ir.h, 11.4, col, active, TextAlign::Center, true);
        st.push_hit(ir, make_action(val));
        cx += iw + gap;
    }
}

pub(super) fn draw_segmented_u32<F>(
    d2d: &mut D2d,
    st: &mut UiState,
    r: Rect,
    opts: &[(u32, &'static str)],
    current: u32,
    make_action: F,
) where
    F: Fn(u32) -> HitAction,
{
    let t = st.theme.clone();
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.seg_bg);
    d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.divider, 1.0);
    let pad = 2.0;
    let gap = 2.0;
    let iw = ((r.w - pad * 2.0) - gap * (opts.len().saturating_sub(1) as f32)) / opts.len().max(1) as f32;
    let mut cx = r.x + pad;
    for &(val, lbl) in opts {
        let ir = Rect::new(cx, r.y + pad, iw, r.h - pad * 2.0);
        let active = current == val;
        let hov = st.is_hovered(ir);
        if active {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.ctrl_active);
            if t.is_light {
                d2d.stroke_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.divider, 1.0);
            }
        } else if hov {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.0, t.row_hover);
        }
        let col = if active { t.accent } else if hov { t.text_bright } else { t.text_dim };
        d2d.draw_text(lbl, ir.x + 2.0, ir.y, ir.w - 4.0, ir.h, 11.4, col, active, TextAlign::Center, true);
        st.push_hit(ir, make_action(val));
        cx += iw + gap;
    }
}
