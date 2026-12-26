//! Opaque 2-layer anodized metal Direct2D renderer (split by feature module).

mod home;
mod pages_core;
mod pages_phone;
mod widgets;

use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{HitAction, Rect, Tab, TextFocus, UiState, BOT_BAR_H, TOP_BAR_H};
use crate::ui::theme::Rgba;
use widgets::{draw_button, draw_input, draw_micro_switch, draw_switch, BtnStyle};

pub fn draw(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    st.hits.clear();
    st.drag_regions.clear();
    st.input_rects.clear();

    let t = st.theme.clone();
    d2d.begin(t.main_bg);
    d2d.draw_metal_shell(0.0, 0.0, win_w, win_h, &t);

    draw_topbar(d2d, st, win_w);
    draw_bottombar(d2d, st, win_w, win_h);

    let body_top = TOP_BAR_H;
    let body_h = (win_h - TOP_BAR_H - BOT_BAR_H).max(60.0);
    st.content_clip = Rect::new(0.0, body_top, win_w, body_h);

    let pad_x = 26.0;
    let inner_w = (win_w - pad_x * 2.0).max(200.0);
    let hdr_y = body_top + 18.0;

    draw_page_header(d2d, st, pad_x, hdr_y, inner_w);

    let list_top = hdr_y + 44.0;
    let list_h = (body_top + body_h - list_top - 4.0).max(40.0);
    let list_clip = Rect::new(0.0, list_top, win_w, list_h);
    st.content_clip = list_clip;

    d2d.push_clip(list_clip.x, list_clip.y, list_clip.w, list_clip.h);
    let start_y = list_top - st.scroll_y;
    let end_y = match st.tab {
        Tab::Home => home::draw_home(d2d, st, pad_x, start_y, inner_w),
        Tab::Voice => pages_core::draw_voice(d2d, st, pad_x, start_y, inner_w),
        Tab::Commands => pages_core::draw_commands(d2d, st, pad_x, start_y, inner_w),
        Tab::Search => pages_core::draw_search(d2d, st, pad_x, start_y, inner_w),
        Tab::Companion => pages_phone::draw_companion(d2d, st, pad_x, start_y, inner_w),
        Tab::Scrcpy => pages_phone::draw_scrcpy(d2d, st, pad_x, start_y, inner_w),
        Tab::System => pages_core::draw_system(d2d, st, pad_x, start_y, inner_w),
        Tab::About => pages_core::draw_about(d2d, st, pad_x, start_y, inner_w),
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

    if st.max_scroll > 1.0 {
        let ratio = (list_h / total_h).clamp(0.12, 1.0);
        let th = (list_h * ratio).max(24.0);
        let ty = list_top + (list_h - th) * (st.scroll_y / st.max_scroll);
        d2d.fill_rect(win_w - 6.0, ty, 3.5, th, t.thumb);
    }

    if st.show_term_modal {
        pages_phone::draw_terminal_modal(d2d, st, win_w, win_h);
    } else if st.home_show_shortcut_modal {
        home::draw_add_shortcut_modal(d2d, st, win_w, win_h);
    } else if st.home_show_app_modal {
        home::draw_add_app_modal(d2d, st, win_w, win_h);
    } else if st.home_show_link_modal {
        home::draw_add_link_modal(d2d, st, win_w, win_h);
    }

    if let Some(msg) = st.toast.clone() {
        let tw = (d2d.measure_text_w(&msg, 12.0, false) + 28.0).clamp(96.0, 420.0);
        let tx = (win_w - tw) * 0.5;
        let ty = win_h - BOT_BAR_H - 38.0;
        d2d.fill_rounded(tx, ty, tw, 28.0, 2.0, t.toast_bg);
        d2d.stroke_rounded(tx, ty, tw, 28.0, 2.0, t.outer_border, 1.0);
        d2d.draw_text(&msg, tx, ty, tw, 28.0, 11.5, t.text_bright, false, TextAlign::Center, true);
    }

    draw_topbar_tooltip(d2d, st, win_w);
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
            d2d.fill_rounded(tx, ty, tw, 22.0, 2.0, t.toast_bg);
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
    d2d.draw_line(0.0, TOP_BAR_H - 0.5, win_w, TOP_BAR_H - 0.5, t.chrome_divider, 1.0);

    let mut x = 6.0;
    for tab in Tab::ALL {
        let r = Rect::new(x, 4.0, 32.0, 28.0);
        let active = st.tab == tab;
        let hov = st.is_hovered(r);
        if active {
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.tab_active);
        } else if hov {
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.tab_hover);
        }
        let col = if active {
            t.accent
        } else if hov {
            t.text_bright
        } else {
            t.text_dim
        };
        draw_tab_icon(d2d, tab, r.x + r.w * 0.5, r.y + r.h * 0.5, col);
        if active {
            d2d.fill_rect(r.x + 8.0, r.y + r.h - 2.0, r.w - 16.0, 1.5, t.accent);
        }
        st.push_hit(r, HitAction::Nav(tab));
        x += 35.0;
    }

    let ctrl_left = win_w - 114.0;
    if ctrl_left > x + 120.0 {
        let mid_txt = format!("Inex Link · {}", st.tab.title());
        d2d.draw_text(&mid_txt, 0.0, 0.0, win_w, TOP_BAR_H, 11.5, t.text_dim, false, TextAlign::Center, true);
    }
    if ctrl_left > x {
        st.drag_regions.push(Rect::new(x, 0.0, ctrl_left - x, TOP_BAR_H));
    }

    // Window controls: Minimize (—), Maximize/Restore (□/❐), Close (×)
    let min_r = Rect::new(win_w - 114.0, 0.0, 38.0, TOP_BAR_H);
    let max_r = Rect::new(win_w - 76.0, 0.0, 38.0, TOP_BAR_H);
    let cls_r = Rect::new(win_w - 38.0, 0.0, 38.0, TOP_BAR_H);
    if st.is_hovered(min_r) {
        d2d.fill_rect(min_r.x, min_r.y, min_r.w, min_r.h, t.tab_hover);
    }
    if st.is_hovered(max_r) {
        d2d.fill_rect(max_r.x, max_r.y, max_r.w, max_r.h, t.tab_hover);
    }
    if st.is_hovered(cls_r) {
        d2d.fill_rect(cls_r.x, cls_r.y, cls_r.w, cls_r.h, Rgba::rgb(196, 43, 28));
    }
    d2d.draw_line(min_r.x + 14.0, 18.0, min_r.x + 24.0, 18.0, t.text_muted, 1.25);
    if st.is_maximized {
        d2d.stroke_rect(max_r.x + 15.5, 12.5, 7.5, 7.5, t.text_muted, 1.15);
        d2d.stroke_rect(max_r.x + 13.5, 14.5, 7.5, 7.5, t.text_muted, 1.15);
    } else {
        d2d.stroke_rect(max_r.x + 14.0, 13.0, 10.0, 10.0, t.text_muted, 1.2);
    }
    let ccol = if st.is_hovered(cls_r) { Rgba::rgb(255, 255, 255) } else { t.text_muted };
    d2d.draw_line(cls_r.x + 14.0, 13.0, cls_r.x + 24.0, 23.0, ccol, 1.25);
    d2d.draw_line(cls_r.x + 24.0, 13.0, cls_r.x + 14.0, 23.0, ccol, 1.25);
    st.push_hit(min_r, HitAction::WinMinimize);
    st.push_hit(max_r, HitAction::WinMaximize);
    st.push_hit(cls_r, HitAction::WinClose);
}

fn draw_tab_icon(d2d: &D2d, tab: Tab, cx: f32, cy: f32, col: Rgba) {
    let sw = 1.4;
    match tab {
        Tab::Home => {
            d2d.stroke_polyline(&[(cx - 6.4, cy - 0.6), (cx, cy - 6.2), (cx + 6.4, cy - 0.6)], col, sw);
            d2d.stroke_polyline(
                &[(cx - 4.6, cy - 1.4), (cx - 4.6, cy + 5.8), (cx + 4.6, cy + 5.8), (cx + 4.6, cy - 1.4)],
                col,
                sw,
            );
            d2d.stroke_polyline(
                &[(cx - 1.6, cy + 5.8), (cx - 1.6, cy + 1.8), (cx + 1.6, cy + 1.8), (cx + 1.6, cy + 5.8)],
                col,
                sw,
            );
        }
        Tab::Voice => {
            d2d.stroke_rounded(cx - 2.3, cy - 6.6, 4.6, 8.2, 2.3, col, sw);
            d2d.stroke_arc((cx - 4.8, cy - 1.2), (cx + 4.8, cy - 1.2), 4.8, 4.8, false, false, col, sw);
            d2d.draw_line(cx, cy + 3.6, cx, cy + 6.4, col, sw);
            d2d.draw_line(cx - 2.5, cy + 6.4, cx + 2.5, cy + 6.4, col, sw);
        }
        Tab::Search => {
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
            d2d.stroke_rounded(cx - 4.1, cy - 6.8, 8.2, 13.6, 1.8, col, sw);
            d2d.draw_line(cx - 1.5, cy + 4.4, cx + 1.5, cy + 4.4, col, sw);
        }
        Tab::Scrcpy => {
            d2d.stroke_rounded(cx - 6.8, cy - 5.4, 13.6, 10.8, 1.6, col, sw);
            d2d.fill_circle(cx - 4.1, cy + 2.8, 1.0, col);
            d2d.stroke_arc((cx - 4.1, cy - 0.1), (cx - 1.2, cy + 2.8), 2.9, 2.9, false, true, col, 1.25);
            d2d.stroke_arc((cx - 4.1, cy - 2.6), (cx + 1.3, cy + 2.8), 5.4, 5.4, false, true, col, 1.25);
        }
        Tab::System => {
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
            d2d.stroke_rounded(cx - 6.8, cy - 5.4, 13.6, 10.8, 1.8, col, sw);
            d2d.stroke_polyline(&[(cx - 3.6, cy - 2.0), (cx - 1.2, cy), (cx - 3.6, cy + 2.0)], col, sw);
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
    d2d.fill_rect(0.0, y, win_w, BOT_BAR_H, t.bot_bg);
    d2d.draw_line(0.0, y + 0.5, win_w, y + 0.5, t.chrome_divider, 1.0);

    let foot_left = if !st.home_boost_note.is_empty() && !st.home_boosting {
        format!("Inex Link  ·  {}", st.home_boost_note)
    } else {
        "Inex Link".to_string()
    };
    let foot_w = (win_w - 170.0).max(80.0);
    d2d.draw_text(&foot_left, 16.0, y, foot_w, BOT_BAR_H, 11.2, t.text_dim, false, TextAlign::Left, true);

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
        Tab::Home => "PC cleanup, quick shortcuts & edge toolbar".to_string(),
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
                String::new()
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
        Tab::Home => {
            let tb_on = st.settings.circle_search.on_screen_trigger;
            let sw_r = Rect::new(x + w + 10.0 - 32.0, y + 6.5, 32.0, 16.0);
            draw_switch(d2d, &t, sw_r, tb_on);
            st.push_hit(Rect::new(sw_r.x - 52.0, y + 2.0, 88.0, 25.0), HitAction::HomeToggleToolbar);
            d2d.draw_text("Toolbar", sw_r.x - 52.0, y + 2.0, 46.0, 25.0, 11.5, t.text_bright, false, TextAlign::Right, true);
            if tb_on {
                let sep_x = sw_r.x - 62.0;
                d2d.draw_line(sep_x, y + 7.0, sep_x, y + 22.0, t.divider, 1.0);
                let ah_on = st.settings.home.toolbar_auto_hide;
                let ah_sw = Rect::new(sep_x - 10.0 - 22.0, y + 9.0, 22.0, 11.0);
                draw_micro_switch(d2d, &t, ah_sw, ah_on);
                let lbl_w = 54.0;
                d2d.draw_text("Auto-hide", ah_sw.x - lbl_w - 5.0, y + 4.0, lbl_w, 21.0, 10.2, t.text_dim, false, TextAlign::Right, true);
                st.push_hit(Rect::new(ah_sw.x - lbl_w - 8.0, y + 4.0, lbl_w + 32.0, 21.0), HitAction::HomeToggleAutoHide);
            }
        }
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
            if st.settings.companion.auth_token.is_none() {
                let lbl = if st.comp_qr.is_some() { "Hide QR" } else { "Generate QR" };
                let bw = if st.comp_qr.is_some() { 76.0 } else { 96.0 };
                let br = Rect::new(x + w - bw, y + 2.0, bw, 25.0);
                draw_button(d2d, st, br, lbl, BtnStyle::Accent, HitAction::ToggleCompanionQr);
            }
        }
        Tab::Scrcpy if st.settings.module_enabled("scrcpy") || st.mirror_running || st.mirror_starting => {
            let active_or_starting = st.mirror_running || st.mirror_starting;
            let start_lbl = if active_or_starting { "Stop" } else { "Start" };
            let s_r = Rect::new(x + w - 62.0, y + 2.0, 62.0, 25.0);
            let r_r = Rect::new(s_r.x - 76.0, y + 2.0, 68.0, 25.0);
            draw_button(d2d, st, r_r, "Refresh", BtnStyle::Neutral, HitAction::MirrorRefresh);
            draw_button(
                d2d,
                st,
                s_r,
                start_lbl,
                if active_or_starting { BtnStyle::Danger } else { BtnStyle::Accent },
                HitAction::MirrorStartStop,
            );
        }
        _ => {}
    }
}
