//! Borderless Matte Native Direct2D renderer matching nexus-matte-v2.html.

use crate::ui::commands_data::{lang_label, COMMAND_GROUPS};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{HitAction, Rect, Tab, TextFocus, UiState, BOT_BAR_H, TOP_BAR_H};
use crate::ui::theme::Rgba;

pub fn draw(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    st.hits.clear();
    st.drag_regions.clear();

    let t = st.theme.clone();
    d2d.begin(t.main_bg);

    draw_topbar(d2d, st, win_w);
    draw_bottombar(d2d, st, win_w, win_h);

    let body_top = TOP_BAR_H;
    let body_h = (win_h - TOP_BAR_H - BOT_BAR_H).max(60.0);
    st.content_clip = Rect::new(0.0, body_top, win_w, body_h);

    let pad_x = 26.0;
    let inner_w = (win_w - pad_x * 2.0).max(200.0);
    let hdr_y = body_top + 18.0;

    // Static page header row inside workspace (zero overlapping tooltips)
    draw_page_header(d2d, st, pad_x, hdr_y, inner_w);

    // Scrollable page body
    let list_top = hdr_y + 44.0;
    let list_h = (body_top + body_h - list_top - 4.0).max(40.0);
    let list_clip = Rect::new(0.0, list_top, win_w, list_h);
    st.content_clip = list_clip;

    d2d.push_clip(list_clip.x, list_clip.y, list_clip.w, list_clip.h);
    let start_y = list_top - st.scroll_y;
    let end_y = match st.tab {
        Tab::Voice => draw_voice(d2d, st, pad_x, start_y, inner_w),
        Tab::Commands => draw_commands(d2d, st, pad_x, start_y, inner_w),
        Tab::Search => draw_search(d2d, st, pad_x, start_y, inner_w),
        Tab::Companion => draw_companion(d2d, st, pad_x, start_y, inner_w),
        Tab::Scrcpy => draw_scrcpy(d2d, st, pad_x, start_y, inner_w),
        Tab::System => draw_system(d2d, st, pad_x, start_y, inner_w),
        Tab::About => draw_about(d2d, st, pad_x, start_y, inner_w),
    };
    d2d.pop_clip();

    let total_h = (end_y - start_y) + 18.0;
    st.max_scroll = (total_h - list_h).max(0.0);
    if st.scroll_y > st.max_scroll {
        st.scroll_y = st.max_scroll;
    }
    if st.scroll_y < 0.0 {
        st.scroll_y = 0.0;
    }

    // Crisp 4px borderless scrollbar thumb
    if st.max_scroll > 1.0 {
        let ratio = (list_h / total_h).clamp(0.12, 1.0);
        let th = (list_h * ratio).max(24.0);
        let ty = list_top + (list_h - th) * (st.scroll_y / st.max_scroll);
        d2d.fill_rect(win_w - 6.0, ty, 3.5, th, t.thumb);
    }

    // Modal sits on top of page content and captures clicks
    if st.show_term_modal {
        draw_terminal_modal(d2d, st, win_w, win_h);
    }

    // Quiet bottom-center toast
    if let Some(msg) = st.toast.clone() {
        let tw = (d2d.measure_text_w(&msg, 12.0, false) + 28.0).clamp(96.0, 420.0);
        let tx = (win_w - tw) * 0.5;
        let ty = win_h - BOT_BAR_H - 38.0;
        d2d.fill_rounded(tx, ty, tw, 28.0, 2.0, t.accent_tint.with_alpha(0.92));
        d2d.stroke_rounded(tx, ty, tw, 28.0, 2.0, t.divider, 1.0);
        d2d.draw_text(&msg, tx, ty, tw, 28.0, 11.5, t.text_bright, false, TextAlign::Center, true);
    }

    // Hover tooltip for topbar tab icons (drawn above clipped body)
    draw_topbar_tooltip(d2d, st, win_w);

    // Crisp 1px outer frame around sharp glass window
    d2d.stroke_rect(0.0, 0.0, win_w, win_h, t.outer_border, 1.0);

    let _ = d2d.end();
}

fn draw_topbar_tooltip(d2d: &mut D2d, st: &UiState, win_w: f32) {
    let t = &st.theme;
    let mut x = 6.0;
    for tab in Tab::ALL {
        let r = Rect::new(x, 4.0, 32.0, 28.0);
        if st.is_hovered(r) {
            let lbl = tab.title();
            let tw = (d2d.measure_text_w(lbl, 11.0, false) + 16.0).max(48.0);
            let tx = (r.x + (r.w - tw) * 0.5).clamp(6.0, (win_w - tw - 6.0).max(6.0));
            let ty = TOP_BAR_H + 4.0;
            d2d.fill_rounded(tx, ty, tw, 22.0, 2.0, t.accent_tint.with_alpha(0.94));
            d2d.stroke_rounded(tx, ty, tw, 22.0, 2.0, t.outer_border, 1.0);
            d2d.draw_text(lbl, tx, ty, tw, 22.0, 11.0, t.text_bright, false, TextAlign::Center, true);
            break;
        }
        x += 35.0;
    }
}

fn draw_topbar(d2d: &mut D2d, st: &mut UiState, win_w: f32) {
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, win_w, TOP_BAR_H, t.top_bg);
    d2d.draw_line(0.0, TOP_BAR_H - 0.5, win_w, TOP_BAR_H - 0.5, t.divider, 1.0);

    let mut x = 6.0;
    for tab in Tab::ALL {
        let r = Rect::new(x, 4.0, 32.0, 28.0);
        let active = st.tab == tab;
        let hov = st.is_hovered(r);
        if active {
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.ctrl_active);
        } else if hov {
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.ctrl_hover);
        }
        let col = if active {
            t.accent
        } else if hov {
            t.text_bright
        } else {
            t.text_dim
        };
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        draw_tab_icon(d2d, tab, cx, cy, col);
        if active {
            d2d.fill_rect(r.x + 8.0, r.y + r.h - 2.0, r.w - 16.0, 1.5, t.accent);
        }
        st.push_hit(r, HitAction::Nav(tab));
        x += 35.0;
    }

    // Draggable empty space + centered window label
    let ctrl_left = win_w - 114.0;
    if ctrl_left > x + 120.0 {
        let mid_txt = format!("Nexus · {}", st.tab.title());
        d2d.draw_text(
            &mid_txt,
            0.0,
            0.0,
            win_w,
            TOP_BAR_H,
            11.5,
            t.text_dim,
            false,
            TextAlign::Center,
            true,
        );
    }
    if ctrl_left > x {
        st.drag_regions.push(Rect::new(x, 0.0, ctrl_left - x, TOP_BAR_H));
    }

    // Window controls (—, □, ×)
    let min_r = Rect::new(win_w - 114.0, 0.0, 38.0, TOP_BAR_H);
    let max_r = Rect::new(win_w - 76.0, 0.0, 38.0, TOP_BAR_H);
    let cls_r = Rect::new(win_w - 38.0, 0.0, 38.0, TOP_BAR_H);
    if st.is_hovered(min_r) {
        d2d.fill_rect(min_r.x, min_r.y, min_r.w, min_r.h, t.ctrl_hover);
    }
    if st.is_hovered(max_r) {
        d2d.fill_rect(max_r.x, max_r.y, max_r.w, max_r.h, t.ctrl_hover);
    }
    if st.is_hovered(cls_r) {
        d2d.fill_rect(cls_r.x, cls_r.y, cls_r.w, cls_r.h, Rgba::rgb(196, 43, 28));
    }
    d2d.draw_line(min_r.x + 14.0, 18.0, min_r.x + 24.0, 18.0, t.text_muted, 1.25);
    d2d.stroke_rect(max_r.x + 14.0, 13.0, 10.0, 10.0, t.text_muted, 1.2);
    let ccol = if st.is_hovered(cls_r) {
        Rgba::rgb(255, 255, 255)
    } else {
        t.text_muted
    };
    d2d.draw_line(cls_r.x + 14.0, 13.0, cls_r.x + 24.0, 23.0, ccol, 1.25);
    d2d.draw_line(cls_r.x + 24.0, 13.0, cls_r.x + 14.0, 23.0, ccol, 1.25);
    st.push_hit(min_r, HitAction::WinMinimize);
    st.push_hit(max_r, HitAction::WinMaximize);
    st.push_hit(cls_r, HitAction::WinClose);
}

fn draw_tab_icon(d2d: &D2d, tab: Tab, cx: f32, cy: f32, col: Rgba) {
    let sw = 1.4;
    match tab {
        Tab::Voice => {
            // Crisp microphone capsule, U-cradle arc, stem, and base
            d2d.stroke_rounded(cx - 2.3, cy - 6.6, 4.6, 8.2, 2.3, col, sw);
            d2d.stroke_arc(
                (cx - 4.8, cy - 1.2),
                (cx + 4.8, cy - 1.2),
                4.8,
                4.8,
                false,
                false,
                col,
                sw,
            );
            d2d.draw_line(cx, cy + 3.6, cx, cy + 6.4, col, sw);
            d2d.draw_line(cx - 2.5, cy + 6.4, cx + 2.5, cy + 6.4, col, sw);
        }
        Tab::Search => {
            // Scan-frame corner brackets + centered magnifying glass
            let o = 6.2;
            let l = 2.9;
            d2d.stroke_polyline(&[(cx - o, cy - o + l), (cx - o, cy - o), (cx - o + l, cy - o)], col, sw);
            d2d.stroke_polyline(&[(cx + o - l, cy - o), (cx + o, cy - o), (cx + o, cy - o + l)], col, sw);
            d2d.stroke_polyline(&[(cx - o, cy + o - l), (cx - o, cy + o), (cx - o + l, cy + o)], col, sw);
            d2d.stroke_polyline(&[(cx + o - l, cy + o), (cx + o, cy + o), (cx + o, cy + o - l)], col, sw);
            d2d.stroke_circle(cx - 0.8, cy - 0.8, 2.8, col, sw);
            d2d.draw_line(cx + 1.3, cy + 1.3, cx + 3.3, cy + 3.3, col, sw);
        }
        Tab::Companion => {
            // Clean smartphone outline with bottom indicator bar
            d2d.stroke_rounded(cx - 4.1, cy - 6.8, 8.2, 13.6, 1.8, col, sw);
            d2d.draw_line(cx - 1.5, cy + 4.4, cx + 1.5, cy + 4.4, col, sw);
        }
        Tab::Scrcpy => {
            // Monitor outline opening cleanly around an overlapping phone bezel (no opaque mask box)
            d2d.stroke_polyline(
                &[
                    (cx + 0.6, cy + 2.6),
                    (cx - 6.6, cy + 2.6),
                    (cx - 6.6, cy - 5.8),
                    (cx + 4.4, cy - 5.8),
                    (cx + 4.4, cy - 2.6),
                ],
                col,
                sw,
            );
            d2d.draw_line(cx - 1.6, cy + 2.6, cx - 1.6, cy + 5.6, col, sw);
            d2d.draw_line(cx - 4.2, cy + 5.6, cx + 0.6, cy + 5.6, col, sw);
            d2d.stroke_rounded(cx + 1.9, cy - 1.4, 4.9, 8.0, 1.1, col, sw);
        }
        Tab::System => {
            // Smooth 6-tooth vector gear polygon + center bore
            let mut pts = Vec::with_capacity(24);
            let teeth = 6;
            for i in 0..(teeth * 4) {
                let step = i % 4;
                let base_a = (i as f32 / (teeth * 4) as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let r = if step == 1 || step == 2 { 6.6 } else { 4.8 };
                pts.push((cx + base_a.cos() * r, cy + base_a.sin() * r));
            }
            d2d.stroke_polygon(&pts, col, 1.25);
            d2d.stroke_circle(cx, cy, 2.2, col, 1.3);
        }
        Tab::Commands => {
            // Rounded terminal window frame + >_ prompt
            d2d.stroke_rounded(cx - 6.8, cy - 5.4, 13.6, 10.8, 1.8, col, sw);
            d2d.stroke_polyline(
                &[
                    (cx - 3.6, cy - 2.0),
                    (cx - 1.2, cy),
                    (cx - 3.6, cy + 2.0),
                ],
                col,
                sw,
            );
            d2d.draw_line(cx + 0.3, cy + 2.0, cx + 3.8, cy + 2.0, col, sw);
        }
        Tab::About => {
            d2d.stroke_circle(cx, cy, 6.4, col, sw);
            d2d.fill_circle(cx, cy - 2.8, 0.9, col);
            d2d.draw_line(cx, cy - 0.5, cx, cy + 3.4, col, sw);
        }
    }
}

fn draw_bottombar(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    let t = st.theme.clone();
    let y = win_h - BOT_BAR_H;
    let cy = y + BOT_BAR_H * 0.5;
    d2d.fill_rect(0.0, y, win_w, BOT_BAR_H, t.bot_bg);
    d2d.draw_line(0.0, y + 0.5, win_w, y + 0.5, t.divider, 1.0);

    let voice_on = st.settings.module_enabled("voice");
    let (vdot, vlbl) = if !voice_on {
        (t.text_dim.with_alpha(0.55), "Voice off")
    } else if st.mic_muted {
        (t.danger, "Mic muted")
    } else if st.voice_status == "Processing" {
        (t.accent, "Processing")
    } else if st.voice_status == "Completed" {
        (t.accent, "Done")
    } else if st.voice_status == "Unknown" {
        (t.danger, "Failed")
    } else {
        (t.accent, "Listening")
    };

    let (pdot, plbl) = if let Some(dev) = &st.settings.companion.paired_device {
        if st.settings.companion.auth_token.is_some() {
            (t.accent, dev.clone())
        } else {
            (t.text_dim.with_alpha(0.55), "No phone".to_string())
        }
    } else {
        (t.text_dim.with_alpha(0.55), "No phone".to_string())
    };

    let (mdot, mlbl) = if st.mirror_running {
        (t.accent, "Mirror live")
    } else {
        (t.text_dim.with_alpha(0.55), "Mirror off")
    };

    let mut cx = 16.0;
    let items: [(Rgba, &str); 3] = [(vdot, vlbl), (pdot, plbl.as_str()), (mdot, mlbl)];
    for (idx, (dot, txt)) in items.iter().enumerate() {
        let tw = d2d.measure_text_w(txt, 11.2, false);
        if cx + tw + 24.0 > win_w - 150.0 {
            break;
        }
        if idx > 0 {
            d2d.draw_text("·", cx, y, 12.0, BOT_BAR_H, 11.5, t.text_dim.with_alpha(0.55), false, TextAlign::Center, true);
            cx += 18.0;
        }
        d2d.fill_circle(cx + 3.0, cy, 2.7, *dot);
        d2d.draw_text(txt, cx + 11.0, y, tw + 4.0, BOT_BAR_H, 11.2, t.text_muted, false, TextAlign::Left, true);
        cx += 11.0 + tw + 8.0;
    }

    let ver = concat!("v", env!("CARGO_PKG_VERSION"));
    let vw = d2d.measure_text_w(ver, 11.2, false);
    let ver_x = win_w - vw - 16.0;
    d2d.draw_text(ver, ver_x, y, vw + 2.0, BOT_BAR_H, 11.2, t.text_dim, false, TextAlign::Right, true);
    let sep_x = ver_x - 16.0;
    d2d.draw_text("·", sep_x, y, 12.0, BOT_BAR_H, 11.5, t.text_dim.with_alpha(0.55), false, TextAlign::Center, true);

    let mw = d2d.measure_text_w(t.mode_name, 11.2, false) + 8.0;
    let mode_r = Rect::new(sep_x - mw - 2.0, y, mw, BOT_BAR_H);
    let mhov = st.is_hovered(mode_r);
    d2d.draw_text(
        t.mode_name,
        mode_r.x,
        mode_r.y,
        mode_r.w,
        mode_r.h,
        11.2,
        if mhov { t.text_bright } else { t.text_muted },
        false,
        TextAlign::Right,
        true,
    );
    st.push_hit(mode_r, HitAction::Nav(Tab::System));
}

fn draw_page_header(d2d: &mut D2d, st: &mut UiState, x: f32, y: f32, w: f32) {
    let t = st.theme.clone();
    let title = st.tab.title();
    let tw = d2d.measure_text_w(title, 17.0, true);
    d2d.draw_text(title, x, y, tw + 6.0, 28.0, 17.0, t.text_bright, true, TextAlign::Left, true);

    let sub = match st.tab {
        Tab::Voice => {
            if !st.settings.module_enabled("voice") {
                "Disabled".to_string()
            } else if st.mic_muted {
                "Muted".to_string()
            } else {
                format!("Listening · \"{}\"", st.default_wake_phrase())
            }
        }
        Tab::Commands => "English & Banglish".to_string(),
        Tab::Search => {
            if !st.settings.module_enabled("search") {
                "Disabled".to_string()
            } else if st.cs_registered {
                format!("Ready · {}", st.settings.circle_search.hotkey)
            } else {
                st.settings.circle_search.hotkey.clone()
            }
        }
        Tab::Companion => {
            if st.settings.companion.auth_token.is_some() {
                st.settings
                    .companion
                    .paired_device
                    .clone()
                    .unwrap_or_else(|| "Paired".to_string())
            } else if st.comp_qr.is_some() {
                "Waiting for scan".to_string()
            } else {
                "Unpaired".to_string()
            }
        }
        Tab::Scrcpy => {
            if !st.settings.module_enabled("scrcpy") {
                "Disabled".to_string()
            } else {
                st.mirror_prefs.summary()
            }
        }
        Tab::System => t.mode_name.to_string(),
        Tab::About => String::new(),
    };
    if !sub.is_empty() {
        d2d.draw_text(
            &sub,
            x + tw + 14.0,
            y + 2.0,
            (w - tw - 220.0).max(80.0),
            26.0,
            12.0,
            t.text_dim,
            false,
            TextAlign::Left,
            true,
        );
    }

    match st.tab {
        Tab::Commands => {
            let sr = Rect::new(x + w - 176.0, y + 2.0, 176.0, 25.0);
            draw_input(d2d, st, sr, &st.cmd_search.clone(), "Search commands…", st.focus == TextFocus::CmdSearch, HitAction::FocusInput(TextFocus::CmdSearch));
            if !st.cmd_search.is_empty() {
                let cr = Rect::new(sr.x + sr.w - 22.0, sr.y, 22.0, sr.h);
                d2d.draw_text("×", cr.x, cr.y, cr.w, cr.h, 13.0, if st.is_hovered(cr) { t.text_bright } else { t.text_dim }, false, TextAlign::Center, true);
                st.push_hit(cr, HitAction::ClearCmdSearch);
            }
        }
        Tab::Search => {
            let br = Rect::new(x + w - 74.0, y + 2.0, 74.0, 25.0);
            draw_button(d2d, st, br, "Launch", BtnStyle::Accent, HitAction::LaunchCircleSearch);
        }
        Tab::Companion => {
            if st.settings.companion.auth_token.is_some() {
                let br = Rect::new(x + w - 74.0, y + 2.0, 74.0, 25.0);
                draw_button(d2d, st, br, "Unpair", BtnStyle::Danger, HitAction::UnpairCompanion);
            } else {
                let lbl = if st.comp_qr.is_some() { "Hide QR" } else { "Generate QR" };
                let bw = if st.comp_qr.is_some() { 76.0 } else { 96.0 };
                let br = Rect::new(x + w - bw, y + 2.0, bw, 25.0);
                draw_button(d2d, st, br, lbl, BtnStyle::Accent, HitAction::ToggleCompanionQr);
            }
        }
        Tab::Scrcpy => {
            let start_lbl = if st.mirror_running { "Stop" } else { "Start" };
            let s_r = Rect::new(x + w - 62.0, y + 2.0, 62.0, 25.0);
            let r_r = Rect::new(s_r.x - 76.0, y + 2.0, 68.0, 25.0);
            draw_button(d2d, st, r_r, "Refresh", BtnStyle::Neutral, HitAction::MirrorRefresh);
            draw_button(
                d2d,
                st,
                s_r,
                start_lbl,
                if st.mirror_running { BtnStyle::Danger } else { BtnStyle::Accent },
                HitAction::MirrorStartStop,
            );
        }
        _ => {}
    }
}

fn draw_voice(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let voice_on = st.settings.module_enabled("voice");

    // Inline live mic strip (real cpal RMS meter)
    let strip = Rect::new(x - 10.0, y, w + 20.0, 52.0);
    d2d.fill_rounded(strip.x, strip.y, strip.w, strip.h, 2.0, t.surface_bg);
    d2d.stroke_rounded(strip.x, strip.y, strip.w, strip.h, 2.0, t.card_border, 1.0);

    let mx0 = x + 4.0;
    let mid_y = strip.y + strip.h * 0.5;
    let active_mic = voice_on && !st.mic_muted;
    for (i, lvl) in st.meter_bars.iter().enumerate() {
        let h = if active_mic { (2.5 + lvl * 12.5).clamp(2.5, 15.0) } else { 2.0 };
        let col = if active_mic {
            t.ok.with_alpha(0.55 + 0.45 * lvl.clamp(0.0, 1.0))
        } else {
            t.text_dim.with_alpha(0.35)
        };
        d2d.fill_rounded(mx0 + i as f32 * 5.0, mid_y - h * 0.5, 2.6, h, 1.0, col);
    }

    let lbl_x = mx0 + 70.0;
    let txt_w = (strip.x + strip.w - lbl_x - 148.0).max(80.0);
    let (slbl, scol) = if !voice_on {
        ("Disabled", t.text_dim)
    } else if st.mic_muted {
        ("Muted", t.danger)
    } else {
        (st.voice_status.as_str(), t.accent)
    };
    d2d.draw_text(slbl, lbl_x, strip.y + 8.0, txt_w, 18.0, 12.5, scol, true, TextAlign::Left, true);
    let log_str = st.voice_log.clone();
    d2d.draw_text(&log_str, lbl_x, strip.y + 26.0, txt_w, 17.0, 11.5, t.text_dim, false, TextAlign::Left, true);

    let clr_r = Rect::new(strip.x + strip.w - 64.0, mid_y - 12.5, 52.0, 25.0);
    let mute_r = Rect::new(clr_r.x - 68.0, mid_y - 12.5, 62.0, 25.0);
    draw_button(d2d, st, mute_r, if st.mic_muted { "Unmute" } else { "Mute" }, BtnStyle::Neutral, HitAction::ToggleMicMute);
    draw_button(d2d, st, clr_r, "Clear", BtnStyle::Neutral, HitAction::ClearVoiceLog);
    y += 64.0;

    y = draw_section_label(d2d, &t, x, y, "Wake & Speech");
    y = draw_switch_row(d2d, st, x, y, w, "Enable Voice Command", None, voice_on, true, HitAction::ToggleModule("voice"));

    let dim_alpha = if voice_on { 1.0 } else { 0.42 };
    let wake = st.settings.wake_word.clone();
    let wake_opts = [("nexus", "Hey Nexus"), ("jarvis", "Jarvis"), ("nova", "Hey Nova")];
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Primary wake word", x, y - 40.0, 220.0, 40.0, 12.5, t.text_bright.with_alpha(dim_alpha), false, TextAlign::Left, true);
    let seg_w = 228.0;
    let seg_r = Rect::new(x + w - seg_w, y - 32.0, seg_w, 24.0);
    draw_segmented_str(d2d, st, seg_r, &wake_opts, &wake, HitAction::SetWakeWord);

    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Microphone", x, y - 40.0, 180.0, 40.0, 12.5, t.text_bright.with_alpha(dim_alpha), false, TextAlign::Left, true);
    let dev = st.mic_device.clone();
    d2d.draw_mono(&dev, x + 190.0, y - 40.0, w - 190.0, 40.0, 11.5, t.ok.with_alpha(dim_alpha), TextAlign::Right, true);

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Feedback & Island Sync");
    let anim = st.settings.voice_animations;
    let island = st.settings.show_on_island;
    y = draw_switch_row(d2d, st, x, y, w, "Voice animations", None, anim, false, HitAction::ToggleVoiceAnim);
    y = draw_switch_row(d2d, st, x, y, w, "Show on Island", None, island, false, HitAction::ToggleShowOnIsland);
    y
}

fn draw_commands(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let q = st.cmd_search.trim().to_lowercase();
    let mut shown = 0usize;
    for g in COMMAND_GROUPS {
        let hits: Vec<_> = g
            .rows
            .iter()
            .filter(|(a, b, c)| {
                q.is_empty()
                    || a.to_lowercase().contains(&q)
                    || b.to_lowercase().contains(&q)
                    || c.to_lowercase().contains(&q)
            })
            .collect();
        if hits.is_empty() {
            continue;
        }
        shown += hits.len();
        y = draw_section_label(d2d, &t, x, y, g.title);
        for (title, example, tag) in hits {
            let row_y = y;
            y = draw_row_shell(d2d, st, x, y, w, 46.0, false);
            d2d.draw_text(title, x, row_y + 5.0, w - 92.0, 19.0, 12.5, t.text_bright, false, TextAlign::Left, true);
            d2d.draw_text(example, x, row_y + 23.0, w - 92.0, 17.0, 11.5, t.text_dim, false, TextAlign::Left, true);
            d2d.draw_mono(tag, x + w - 84.0, row_y, 84.0, 46.0, 11.5, t.ok, TextAlign::Right, true);
        }
        y += 6.0;
    }
    if shown == 0 {
        d2d.draw_text(
            "No matching commands",
            x,
            y + 32.0,
            w,
            26.0,
            12.5,
            t.text_dim,
            false,
            TextAlign::Center,
            true,
        );
        y += 80.0;
    }
    y
}

fn draw_search(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let on = st.settings.module_enabled("search");
    y = draw_switch_row(d2d, st, x, y, w, "Enable Circle to Search", None, on, true, HitAction::ToggleModule("search"));

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Capture & Translation");
    let pill = st.settings.circle_search.on_screen_trigger;
    y = draw_switch_row(d2d, st, x, y, w, "On-Screen Trigger Pill", None, pill, false, HitAction::ToggleCsPill);

    let row_y = y;
    let hk_sub = st.cs_hotkey_err.clone();
    let row_h = if hk_sub.is_some() { 48.0 } else { 40.0 };
    y = draw_row_shell(d2d, st, x, y, w, row_h, false);
    d2d.draw_text("Global Hotkey", x, row_y + if hk_sub.is_some() { 6.0 } else { 0.0 }, 200.0, if hk_sub.is_some() { 20.0 } else { row_h }, 12.5, t.text_bright, false, TextAlign::Left, true);
    if let Some(err) = hk_sub {
        d2d.draw_text(&err, x, row_y + 25.0, w - 190.0, 17.0, 11.0, t.danger, false, TextAlign::Left, true);
    }
    let btn_r = Rect::new(x + w - 72.0, row_y + (row_h - 25.0) * 0.5, 72.0, 25.0);
    let hk_txt = if st.recording_hotkey {
        "Press key…".to_string()
    } else {
        st.settings.circle_search.hotkey.clone()
    };
    d2d.draw_mono(&hk_txt, btn_r.x - 140.0, row_y, 130.0, row_h, 11.5, if st.recording_hotkey { t.accent } else { t.ok }, TextAlign::Right, true);
    draw_button(d2d, st, btn_r, if st.recording_hotkey { "Cancel" } else { "Record" }, if st.recording_hotkey { BtnStyle::Accent } else { BtnStyle::Neutral }, HitAction::StartHotkeyRecord);

    let act = st.settings.circle_search.default_action.clone();
    let act_opts = [("ask", "Ask"), ("ocr", "OCR"), ("translate", "Translate"), ("lens", "Lens")];
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Default Action", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_str(d2d, st, Rect::new(x + w - 246.0, row_y + 8.0, 246.0, 24.0), &act_opts, &act, HitAction::SetCsAction);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Target Language", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    let lang_r = Rect::new(x + w - 110.0, row_y + 7.5, 110.0, 25.0);
    draw_button(d2d, st, lang_r, &format!("{} ▾", lang_label(&st.settings.circle_search.target_lang)), BtnStyle::Neutral, HitAction::CycleCsLang);

    let tm = st.settings.circle_search.translate_mode.clone();
    let tm_opts = [("in_place", "In-Place"), ("google_web", "Google Web")];
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Translation Mode", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_str(d2d, st, Rect::new(x + w - 168.0, row_y + 8.0, 168.0, 24.0), &tm_opts, &tm, HitAction::SetCsTranslateMode);
    y
}

fn draw_companion(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let on = st.settings.module_enabled("companion");

    if st.phone_wp_dirty {
        st.phone_wp_dirty = false;
        st.phone_wp_bmp = if st.settings.companion.auth_token.is_some() {
            crate::companion::get_cached_wallpaper_bytes()
                .and_then(|bytes| d2d.decode_bitmap(&bytes, 160, 320))
        } else {
            None
        };
    }

    if let Some((sz, bits)) = st.comp_qr.clone() {
        let panel = Rect::new(x - 10.0, y, w + 20.0, 134.0);
        d2d.fill_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.surface_bg);
        d2d.stroke_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.card_border, 1.0);
        d2d.draw_qr(sz, &bits, panel.x + 14.0, panel.y + 13.0, 108.0);
        d2d.draw_text("Scan with Nexus Companion", panel.x + 138.0, panel.y + 34.0, panel.w - 160.0, 22.0, 13.0, t.accent, true, TextAlign::Left, true);
        d2d.draw_text("Keep PC and phone on the same local Wi-Fi network.", panel.x + 138.0, panel.y + 58.0, panel.w - 160.0, 20.0, 12.0, t.text_muted, false, TextAlign::Left, true);
        y += 146.0;
    } else if st.settings.companion.auth_token.is_some() {
        // Minimal phone frame displaying synced Android wallpaper
        let panel = Rect::new(x - 10.0, y, w + 20.0, 86.0);
        d2d.fill_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.surface_bg);
        d2d.stroke_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.card_border, 1.0);
        let px = panel.x + 14.0;
        let py = panel.y + 11.0;
        let pw = 34.0;
        let ph = 64.0;
        d2d.fill_rounded(px, py, pw, ph, 5.0, Rgba::rgb(28, 30, 36));
        if let Some(bmp) = &st.phone_wp_bmp {
            d2d.draw_bitmap(bmp, px + 2.5, py + 2.5, pw - 5.0, ph - 5.0);
        } else {
            d2d.fill_rounded(px + 2.5, py + 2.5, pw - 5.0, ph - 5.0, 3.0, t.ctrl_hover);
            d2d.stroke_rounded(px + 11.0, py + 24.0, 12.0, 18.0, 1.5, t.text_dim, 1.2);
        }
        d2d.stroke_rounded(px, py, pw, ph, 5.0, t.focus_line, 1.1);
        d2d.fill_circle(px + pw * 0.5, py + 6.5, 1.3, Rgba::rgba(0, 0, 0, 190));

        let dev_name = st
            .settings
            .companion
            .paired_device
            .clone()
            .unwrap_or_else(|| "Paired Phone".to_string());
        d2d.draw_text(&dev_name, px + 50.0, panel.y + 22.0, panel.w - 180.0, 22.0, 13.5, t.text_bright, true, TextAlign::Left, true);
        d2d.fill_circle(px + 54.0, panel.y + 52.0, 3.0, t.ok);
        let sub_txt = if st.phone_wp_bmp.is_some() {
            "Paired · Wallpaper synced"
        } else {
            "Paired · Waiting for wallpaper sync"
        };
        d2d.draw_text(sub_txt, px + 62.0, panel.y + 42.0, panel.w - 180.0, 20.0, 11.5, t.text_dim, false, TextAlign::Left, true);
        y += 98.0;
    }

    y = draw_switch_row(d2d, st, x, y, w, "Enable Phone Link", None, on, true, HitAction::ToggleModule("companion"));

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Features");
    let tp = st.settings.companion.touchpad;
    let kb = st.settings.companion.keyboard_relay;
    let rt = st.settings.companion.remote_terminal;
    let isl = st.settings.companion.island_animation;

    y = draw_switch_row(d2d, st, x, y, w, "Wireless Trackpad (120Hz)", None, tp, false, HitAction::ToggleCompTrackpad);
    y = draw_switch_row(d2d, st, x, y, w, "Keyboard Relay", None, kb, false, HitAction::ToggleCompKeyboard);

    // Trackpad sensitivity slider
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Trackpad Sensitivity", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    let track = Rect::new(x + w - 156.0, row_y + 18.5, 110.0, 3.0);
    let frac = ((st.settings.companion.sensitivity - 0.5) / 2.0).clamp(0.0, 1.0);
    d2d.fill_rect(track.x, track.y, track.w, track.h, t.ctrl_hover);
    d2d.fill_rect(track.x, track.y, track.w * frac, track.h, t.accent);
    let kx = track.x + track.w * frac;
    d2d.fill_rounded(kx - 4.5, row_y + 13.5, 9.0, 13.0, 1.0, t.accent);
    let hit_r = Rect::new(track.x - 6.0, row_y + 8.0, track.w + 12.0, 24.0);
    st.sens_slider_rect = track;
    st.push_hit(hit_r, HitAction::SensitivitySlider(track));
    d2d.draw_mono(&format!("{:.1}x", st.settings.companion.sensitivity), x + w - 40.0, row_y, 40.0, 40.0, 11.5, t.ok, TextAlign::Right, true);

    y = draw_switch_row(d2d, st, x, y, w, "Remote Terminal Access", None, rt, false, HitAction::ToggleCompRemoteTerminal);
    y = draw_switch_row(d2d, st, x, y, w, "Animation on Island", None, isl, false, HitAction::ToggleCompIsland);
    y
}

fn draw_scrcpy(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let on = st.settings.module_enabled("scrcpy");
    let status_sub = if st.mirror_running {
        "Mirroring active".to_string()
    } else if st.mirror_checking {
        "Checking USB and Wi-Fi ADB devices…".to_string()
    } else if let Some(d) = st.mirror_devices.first() {
        if d.model.is_empty() {
            d.serial.clone()
        } else {
            d.model.clone()
        }
    } else {
        st.mirror_status.clone()
    };
    y = draw_switch_row(d2d, st, x, y, w, "Enable Screen Mirror", Some(&status_sub), on, true, HitAction::ToggleModule("scrcpy"));

    if let Some((sz, bits)) = st.mirror_qr.clone() {
        y += 8.0;
        let panel = Rect::new(x - 10.0, y, w + 20.0, 134.0);
        d2d.fill_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.surface_bg);
        d2d.stroke_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.card_border, 1.0);
        d2d.draw_qr(sz, &bits, panel.x + 14.0, panel.y + 13.0, 108.0);
        d2d.draw_text("Wireless Debugging QR", panel.x + 138.0, panel.y + 30.0, panel.w - 230.0, 22.0, 13.0, t.accent, true, TextAlign::Left, true);
        let msg = if st.mirror_qr_msg.is_empty() { "Scan with your phone's Wireless debugging" } else { &st.mirror_qr_msg };
        d2d.draw_wrapped_text(msg, panel.x + 138.0, panel.y + 54.0, panel.w - 240.0, 44.0, 12.0, t.text_muted, false, TextAlign::Left);
        draw_button(d2d, st, Rect::new(panel.x + panel.w - 76.0, panel.y + 54.0, 62.0, 25.0), "Cancel", BtnStyle::Neutral, HitAction::MirrorQrToggle);
        y += 144.0;
    }

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Connection");

    if let Some(d) = st.mirror_devices.first().cloned() {
        let row_y = y;
        let label = if d.model.is_empty() { d.serial.clone() } else { format!("{} ({})", d.model, d.state) };
        y = draw_row_shell(d2d, st, x, y, w, 44.0, false);
        d2d.draw_text(&label, x, row_y + 4.0, w - 190.0, 19.0, 12.5, t.accent, false, TextAlign::Left, true);
        d2d.draw_mono(&d.serial, x, row_y + 22.0, w - 190.0, 17.0, 11.0, t.text_dim, TextAlign::Left, true);
        if !d.is_wireless {
            draw_button(d2d, st, Rect::new(x + w - 164.0, row_y + 9.5, 86.0, 25.0), "Make Wi-Fi", BtnStyle::Neutral, HitAction::MirrorMakePermanent(d.serial.clone()));
        }
        draw_button(d2d, st, Rect::new(x + w - 70.0, row_y + 9.5, 70.0, 25.0), "Remove", BtnStyle::Danger, HitAction::MirrorRemoveDevice(d.serial));
    }

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("USB cable", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_button(d2d, st, Rect::new(x + w - 64.0, row_y + 7.5, 64.0, 25.0), "Start", BtnStyle::Neutral, HitAction::MirrorStartUsb);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Wireless QR pairing", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_button(d2d, st, Rect::new(x + w - 78.0, row_y + 7.5, 78.0, 25.0), if st.mirror_qr.is_some() { "Hide QR" } else { "Show QR" }, BtnStyle::Neutral, HitAction::MirrorQrToggle);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("IP & port", x, row_y, 180.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    let conn_r = Rect::new(x + w - 70.0, row_y + 7.5, 70.0, 25.0);
    let port_r = Rect::new(conn_r.x - 58.0, row_y + 7.5, 52.0, 25.0);
    let ip_r = Rect::new(port_r.x - 122.0, row_y + 7.5, 116.0, 25.0);
    draw_input(d2d, st, ip_r, &st.mirror_ip.clone(), "192.168.1.10", st.focus == TextFocus::MirrorIp, HitAction::FocusInput(TextFocus::MirrorIp));
    draw_input(d2d, st, port_r, &st.mirror_port.clone(), "5555", st.focus == TextFocus::MirrorPort, HitAction::FocusInput(TextFocus::MirrorPort));
    draw_button(d2d, st, conn_r, "Connect", BtnStyle::Neutral, HitAction::MirrorConnectIp);

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Stream");
    let p = st.mirror_prefs.clone();

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Resolution", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u16(d2d, st, Rect::new(x + w - 188.0, row_y + 8.0, 188.0, 24.0), &[(1280, "720p"), (1920, "1080p"), (0, "Original")], p.max_size, HitAction::MirrorSetRes);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Bitrate", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u32(d2d, st, Rect::new(x + w - 144.0, row_y + 8.0, 144.0, 24.0), &[(4, "4M"), (8, "8M"), (16, "16M")], p.bitrate_mbps, HitAction::MirrorSetBitrate);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Frame rate", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u16(d2d, st, Rect::new(x + w - 110.0, row_y + 8.0, 110.0, 24.0), &[(60, "60"), (120, "120")], p.max_fps, HitAction::MirrorSetFps);

    y = draw_switch_row(d2d, st, x, y, w, "Turn phone screen off", None, p.turn_screen_off, false, HitAction::MirrorToggleScreenOff);
    y = draw_switch_row(d2d, st, x, y, w, "Phone audio", None, p.audio_enabled, false, HitAction::MirrorToggleAudio);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Audio buffer", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u16(d2d, st, Rect::new(x + w - 186.0, row_y + 8.0, 186.0, 24.0), &[(40, "40 ms"), (120, "120 ms"), (250, "250 ms")], p.audio_buffer_ms, HitAction::MirrorSetAudioBuf);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Audio codec", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_str(d2d, st, Rect::new(x + w - 156.0, row_y + 8.0, 156.0, 24.0), &[("auto", "Auto"), ("opus", "Opus"), ("aac", "AAC")], &p.audio_codec, HitAction::MirrorSetAudioCodec);

    y = draw_switch_row(d2d, st, x, y, w, "Also play on phone", None, p.audio_dup, false, HitAction::MirrorToggleAudioDup);
    y
}

fn draw_system(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    y = draw_section_label(d2d, &t, x, y, "Startup & Updates");
    let launch = st.settings.launch_at_login;
    let upd = st.settings.auto_updater;
    y = draw_switch_row(d2d, st, x, y, w, "Launch at Windows Login", None, launch, false, HitAction::ToggleStartup);
    y = draw_switch_row(d2d, st, x, y, w, "Auto Updates", None, upd, false, HitAction::ToggleAutoUpdater);

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Appearance");
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 42.0, false);
    d2d.draw_text("Theme", x, row_y, 200.0, 42.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    let mode = st.settings.theme_mode.clone();
    draw_segmented_str(
        d2d,
        st,
        Rect::new(x + w - 196.0, row_y + 9.0, 196.0, 24.0),
        &[("dark", "Dark"), ("light", "Light"), ("system", "System")],
        &mode,
        HitAction::SetThemeMode,
    );

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Inex Island");
    let sys_isl = st.settings.island_animations;
    y = draw_switch_row(
        d2d,
        st,
        x,
        y,
        w,
        "Animation on Island",
        None,
        sys_isl,
        false,
        HitAction::ToggleSysIsland,
    );

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Active Modules");
    for (key, lbl) in [
        ("voice", "Voice Command"),
        ("search", "Circle to Search"),
        ("companion", "Phone Link"),
        ("scrcpy", "Screen Mirror"),
    ] {
        let on = st.settings.module_enabled(key);
        y = draw_switch_row(d2d, st, x, y, w, lbl, None, on, false, HitAction::ToggleModule(key));
    }

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Reset");
    let row_y = y;
    let rh = if st.reset_armed { 46.0 } else { 40.0 };
    y = draw_row_shell(d2d, st, x, y, w, rh, false);
    if st.reset_armed {
        d2d.draw_text("Reset App", x, row_y + 5.0, w - 120.0, 18.0, 12.5, t.text_bright, false, TextAlign::Left, true);
        d2d.draw_text("Click again within 4s to confirm", x, row_y + 23.0, w - 120.0, 16.0, 11.5, t.danger, false, TextAlign::Left, true);
    } else {
        d2d.draw_text("Reset App", x, row_y, w - 120.0, rh, 12.5, t.text_bright, false, TextAlign::Left, true);
    }
    draw_button(d2d, st, Rect::new(x + w - 82.0, row_y + (rh - 25.0) * 0.5, 82.0, 25.0), if st.reset_armed { "Confirm" } else { "Reset" }, BtnStyle::Danger, HitAction::ResetApp);
    y
}

fn draw_about(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let card = Rect::new(x - 10.0, y, w + 20.0, 62.0);
    d2d.fill_rounded(card.x, card.y, card.w, card.h, 2.0, t.surface_bg);
    d2d.stroke_rounded(card.x, card.y, card.w, card.h, 2.0, t.card_border, 1.0);
    d2d.stroke_circle(card.x + 25.0, card.y + 31.0, 7.5, t.accent, 1.8);
    d2d.stroke_circle(card.x + 34.0, card.y + 31.0, 7.5, t.text_muted, 1.6);
    let ver = concat!("v", env!("CARGO_PKG_VERSION"));
    d2d.draw_text("Nexus", card.x + 56.0, card.y + 12.0, 56.0, 20.0, 13.5, t.accent, true, TextAlign::Left, true);
    d2d.draw_mono(ver, card.x + 112.0, card.y + 13.0, 60.0, 18.0, 11.5, t.text_dim, TextAlign::Left, true);
    let tag = "Voice automation, Circle to Search, Phone Link & Screen Mirror";
    d2d.draw_text(tag, card.x + 56.0, card.y + 32.0, card.w - 196.0, 18.0, 11.5, t.text_dim, false, TextAlign::Left, true);

    let has_installer = st
        .update_info
        .as_ref()
        .and_then(|u| u.asset_url.as_ref())
        .is_some();
    let upd_lbl = if st.update_downloading {
        format!("Downloading {}%", st.update_progress)
    } else if st.update_checking {
        "Checking…".to_string()
    } else if st.update_available.is_some() && has_installer {
        "Install update".to_string()
    } else if st.update_available.is_some() {
        "Open release".to_string()
    } else {
        "Check updates".to_string()
    };
    let btn_w = if st.update_downloading { 120.0 } else { 104.0 };
    draw_button(d2d, st, Rect::new(card.x + card.w - (btn_w + 14.0), card.y + 18.5, btn_w, 25.0), &upd_lbl, if st.update_available.is_some() { BtnStyle::Accent } else { BtnStyle::Neutral }, HitAction::CheckUpdates);
    y += 72.0;

    if !st.update_status.is_empty() {
        d2d.draw_text(&st.update_status, x, y, w, 20.0, 11.5, if st.update_available.is_some() { t.ok } else { t.text_dim }, false, TextAlign::Left, true);
        y += 24.0;
    }

    let rows: [(&str, &str, Option<HitAction>, Rgba); 4] = [
        ("Developer", "Inexorion", Some(HitAction::OpenUrl("https://github.com/inrwxyz")), t.accent),
        ("Report a bug or suggest a feature", "GitHub Issues ↗", Some(HitAction::OpenUrl("https://github.com/inrwxyz/nexus/issues")), t.text_dim),
        ("Releases & changelog", "GitHub Releases ↗", Some(HitAction::OpenUrl("https://github.com/inrwxyz/nexus/releases")), t.text_dim),
        ("License", "GPL-3.0", None, t.sub),
    ];
    for (lbl, val, act, vcol) in rows {
        let row_y = y;
        let r = Rect::new(x - 10.0, y, w + 20.0, 40.0);
        d2d.fill_rect(r.x, r.y, r.w, r.h, t.surface_bg);
        if st.is_hovered(r) {
            d2d.fill_rect(r.x, r.y, r.w, r.h, t.row_hover);
        }
        d2d.draw_line(r.x, r.y + r.h - 0.5, r.x + r.w, r.y + r.h - 0.5, t.divider, 1.0);
        d2d.draw_text(lbl, x, row_y, w - 160.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
        d2d.draw_text(val, x + w - 150.0, row_y, 150.0, 40.0, 12.0, vcol, false, TextAlign::Right, true);
        if let Some(a) = act {
            st.push_hit(r, a);
        }
        y += 40.0;
    }
    y
}

fn draw_terminal_modal(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, win_w, win_h, Rgba::rgba(0, 0, 0, 175));
    let mw = 460.0_f32.min(win_w - 40.0);
    let mh = 228.0;
    let mx = (win_w - mw) * 0.5;
    let my = (win_h - mh) * 0.5;
    d2d.fill_rounded(mx, my, mw, mh, 2.0, t.accent_tint.with_alpha(0.96));
    d2d.stroke_rounded(mx, my, mw, mh, 2.0, t.focus_line, 1.0);

    d2d.draw_text("Remote Terminal Security Policy", mx + 20.0, my + 16.0, mw - 40.0, 22.0, 14.0, t.danger, true, TextAlign::Left, true);
    d2d.draw_wrapped_text(
        "Enabling Remote Terminal Access allows your paired phone to execute arbitrary Windows PowerShell commands on this PC over local Wi-Fi.",
        mx + 20.0,
        my + 48.0,
        mw - 40.0,
        44.0,
        12.0,
        t.text_bright,
        false,
        TextAlign::Left,
    );
    d2d.draw_wrapped_text(
        "You accept full responsibility for any files modified, deleted, or commands executed through this feature.",
        mx + 20.0,
        my + 94.0,
        mw - 40.0,
        36.0,
        11.5,
        t.text_muted,
        false,
        TextAlign::Left,
    );

    let chk_r = Rect::new(mx + 20.0, my + 138.0, mw - 40.0, 24.0);
    d2d.stroke_rounded(chk_r.x, chk_r.y + 4.0, 16.0, 16.0, 2.0, if st.term_modal_ack { t.accent } else { t.text_dim }, 1.2);
    if st.term_modal_ack {
        d2d.fill_rounded(chk_r.x + 3.0, chk_r.y + 7.0, 10.0, 10.0, 1.0, t.accent);
    }
    d2d.draw_text("I understand and accept full responsibility.", chk_r.x + 26.0, chk_r.y, chk_r.w - 26.0, 24.0, 12.0, t.text_bright, false, TextAlign::Left, true);
    st.push_hit(chk_r, HitAction::TermModalAck);

    let cancel_r = Rect::new(mx + mw - 216.0, my + mh - 42.0, 74.0, 26.0);
    let grant_r = Rect::new(mx + mw - 134.0, my + mh - 42.0, 114.0, 26.0);
    draw_button(d2d, st, cancel_r, "Cancel", BtnStyle::Neutral, HitAction::TermModalCancel);
    if st.term_modal_ack {
        draw_button(d2d, st, grant_r, "Grant Access", BtnStyle::Danger, HitAction::TermModalGrant);
    } else {
        d2d.fill_rounded(grant_r.x, grant_r.y, grant_r.w, grant_r.h, 2.0, t.ctrl_bg);
        d2d.draw_text("Grant Access", grant_r.x, grant_r.y, grant_r.w, grant_r.h, 12.0, t.text_dim, false, TextAlign::Center, true);
    }
}

#[derive(Clone, Copy)]
enum BtnStyle {
    Neutral,
    Accent,
    Danger,
}

fn draw_button(d2d: &mut D2d, st: &mut UiState, r: Rect, label: &str, style: BtnStyle, action: HitAction) {
    let t = &st.theme;
    let hov = st.is_hovered(r);
    let (bg, fg) = match style {
        BtnStyle::Neutral => (if hov { t.ctrl_active } else { t.ctrl_bg }, t.text_bright),
        BtnStyle::Accent => (if hov { t.btn_accent_hover() } else { t.btn_accent_bg() }, t.accent),
        BtnStyle::Danger => (if hov { t.btn_danger_hover() } else { t.btn_danger_bg() }, t.danger),
    };
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, bg);
    d2d.draw_text(label, r.x + 4.0, r.y, r.w - 8.0, r.h, 12.0, fg, false, TextAlign::Center, true);
    st.push_hit(r, action);
}

fn draw_input(d2d: &mut D2d, st: &mut UiState, r: Rect, value: &str, placeholder: &str, focused: bool, action: HitAction) {
    let t = &st.theme;
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if focused { t.ctrl_hover } else { t.ctrl_bg });
    if focused {
        d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.focus_line, 1.0);
    }
    let show = if value.is_empty() { placeholder } else { value };
    let col = if value.is_empty() { t.text_dim } else { t.text_bright };
    d2d.draw_text(show, r.x + 8.0, r.y, r.w - 22.0, r.h, 12.0, col, false, TextAlign::Left, true);
    st.push_hit(r, action);
}

fn draw_section_label(d2d: &mut D2d, t: &crate::ui::theme::Theme, x: f32, y: f32, label: &str) -> f32 {
    d2d.draw_text(label, x, y, 360.0, 20.0, 12.0, t.text_dim, true, TextAlign::Left, true);
    y + 24.0
}

fn draw_row_shell(d2d: &mut D2d, st: &UiState, x: f32, y: f32, w: f32, h: f32, highlight: bool) -> f32 {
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

#[allow(clippy::too_many_arguments)]
fn draw_switch_row(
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
    d2d.fill_rounded(sw.x, sw.y, sw.w, sw.h, 2.0, if on { t.sw_on_track() } else { t.ctrl_hover });
    let kx = if on { sw.x + 19.0 } else { sw.x + 3.0 };
    d2d.fill_rounded(kx, sw.y + 3.0, 10.0, 10.0, 1.0, if on { t.accent } else { t.text_dim });
    st.push_hit(r, action);
    y + h
}

fn draw_segmented_str<F>(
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
    let gap = 2.0;
    let iw = (r.w - gap * (opts.len().saturating_sub(1) as f32)) / opts.len().max(1) as f32;
    let mut cx = r.x;
    for &(val, lbl) in opts {
        let ir = Rect::new(cx, r.y, iw, r.h);
        let active = current == val;
        let hov = st.is_hovered(ir);
        if active {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, t.ctrl_active);
        } else if hov {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, t.row_hover);
        }
        let col = if active {
            t.accent
        } else if hov {
            t.text_bright
        } else {
            t.text_dim
        };
        d2d.draw_text(lbl, ir.x + 2.0, ir.y, ir.w - 4.0, ir.h, 11.5, col, active, TextAlign::Center, true);
        st.push_hit(ir, make_action(val));
        cx += iw + gap;
    }
}

fn draw_segmented_u16<F>(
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
    let gap = 2.0;
    let iw = (r.w - gap * (opts.len().saturating_sub(1) as f32)) / opts.len().max(1) as f32;
    let mut cx = r.x;
    for &(val, lbl) in opts {
        let ir = Rect::new(cx, r.y, iw, r.h);
        let active = current == val;
        let hov = st.is_hovered(ir);
        if active {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, t.ctrl_active);
        } else if hov {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, t.row_hover);
        }
        let col = if active {
            t.accent
        } else if hov {
            t.text_bright
        } else {
            t.text_dim
        };
        d2d.draw_text(lbl, ir.x + 2.0, ir.y, ir.w - 4.0, ir.h, 11.5, col, active, TextAlign::Center, true);
        st.push_hit(ir, make_action(val));
        cx += iw + gap;
    }
}

fn draw_segmented_u32<F>(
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
    let gap = 2.0;
    let iw = (r.w - gap * (opts.len().saturating_sub(1) as f32)) / opts.len().max(1) as f32;
    let mut cx = r.x;
    for &(val, lbl) in opts {
        let ir = Rect::new(cx, r.y, iw, r.h);
        let active = current == val;
        let hov = st.is_hovered(ir);
        if active {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, t.ctrl_active);
        } else if hov {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 2.0, t.row_hover);
        }
        let col = if active {
            t.accent
        } else if hov {
            t.text_bright
        } else {
            t.text_dim
        };
        d2d.draw_text(lbl, ir.x + 2.0, ir.y, ir.w - 4.0, ir.h, 11.5, col, active, TextAlign::Center, true);
        st.push_hit(ir, make_action(val));
        cx += iw + gap;
    }
}
