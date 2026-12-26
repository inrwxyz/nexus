//! Home dashboard tab & shortcut/quick-link/apps modals.

#[path = "home_apps.rs"]
mod apps_ui;

use super::widgets::{
    draw_button, draw_gradient_ring, draw_icon_button, draw_input, draw_section_label,
    draw_small_icon, draw_switch, draw_ui_icon, BtnStyle,
};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{HitAction, Rect, TextFocus, UiState};
use crate::ui::theme::Rgba;

pub(super) fn draw_home(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    use crate::modules::home_tools::{
        extract_domain, format_bytes_short, shortcut_label, MAX_QUICK_LINKS, MAX_SHORTCUTS,
    };

    let t = st.theme.clone();
    let stats = st.sys_stats.clone();
    let sky = if t.is_light { Rgba::rgb(2, 132, 199) } else { Rgba::rgb(56, 189, 248) };

    // 1. Split Top Card (50% Dual RAM + Disk C: Rings & Rocket Boost | 50% Real Disk Cleanup)
    let gap = 12.0;
    let cw = (w + 20.0 - gap) * 0.5;
    let c1 = Rect::new(x - 10.0, y, cw, 106.0);
    let c2 = Rect::new(c1.x + cw + gap, y, cw, 106.0);

    // Left Half: Dual Rings (RAM + Disk C:) + solid Rocket Boost button
    d2d.fill_rounded(c1.x, c1.y, c1.w, c1.h, 3.0, t.surface_bg);
    d2d.stroke_rounded(c1.x, c1.y, c1.w, c1.h, 3.0, t.card_border, 1.0);

    let (disp_ram, spin_off, ring_sw, pulse_ring) = if st.home_boosting {
        let el = st.home_boost_start.map(|t0| t0.elapsed().as_secs_f32()).unwrap_or(0.0);
        let prog = (el / 1.25).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - prog).powi(3);
        let target = if st.home_boost_to_ram > 0 { st.home_boost_to_ram } else { stats.ram_pct };
        let from = st.home_boost_from_ram as f32;
        let p = if prog < 0.42 {
            from * (1.0 - (prog / 0.42) * 0.72)
        } else {
            let k = ((prog - 0.42) / 0.58).clamp(0.0, 1.0);
            let ke = 1.0 - (1.0 - k).powi(3);
            (from * 0.28) + (target as f32 - from * 0.28) * ke
        };
        let s = (prog * std::f32::consts::PI).sin();
        (p.round().clamp(0.0, 100.0) as u32, ease * std::f32::consts::TAU * 2.0, 4.2 + s * 1.4, s)
    } else {
        (stats.ram_pct.min(100), 0.0, 4.2, 0.0)
    };

    let r_rad = 22.0;
    let r_cy = c1.y + 44.0;
    let r1_cx = c1.x + 38.0;
    let r2_cx = c1.x + 98.0;

    if pulse_ring > 0.02 {
        d2d.fill_circle(r1_cx, r_cy, r_rad + 2.0, t.ring_s1.with_alpha(pulse_ring * 0.16));
    }
    d2d.stroke_circle(r1_cx, r_cy, r_rad, t.ring_track, ring_sw);
    if disp_ram > 0 {
        draw_gradient_ring(d2d, &t, r1_cx, r_cy, r_rad, disp_ram, spin_off, ring_sw);
    }
    d2d.draw_text(&format!("{disp_ram}%"), r1_cx - 22.0, r_cy - 10.0, 44.0, 20.0, 11.5, t.text_bright, true, TextAlign::Center, true);
    d2d.draw_text("RAM", r1_cx - 24.0, r_cy + 27.0, 48.0, 16.0, 10.2, t.text_dim, false, TextAlign::Center, true);

    let disk_pct = stats.cpu_pct.min(100);
    d2d.stroke_circle(r2_cx, r_cy, r_rad, t.ring_track, 4.2);
    if disk_pct > 0 {
        // CPU ring stays static on Boost (only RAM ring pulses/spins).
        draw_gradient_ring(d2d, &t, r2_cx, r_cy, r_rad, disk_pct, 0.0, 4.2);
    }
    d2d.draw_text(&format!("{disk_pct}%"), r2_cx - 22.0, r_cy - 10.0, 44.0, 20.0, 11.5, t.text_bright, true, TextAlign::Center, true);
    d2d.draw_text("CPU", r2_cx - 24.0, r_cy + 27.0, 48.0, 16.0, 10.2, t.text_dim, false, TextAlign::Center, true);

    let tx = c1.x + 132.0;
    let b_btn = Rect::new(c1.x + c1.w - 102.0, c1.y + 37.0, 88.0, 32.0);
    let tw_meta = (b_btn.x - tx - 8.0).max(80.0);
    d2d.draw_text("System Memory", tx, c1.y + 22.0, tw_meta, 20.0, 12.8, t.text_bright, true, TextAlign::Left, true);
    let ram_line = if st.home_boosting {
        "Trimming RAM…".to_string()
    } else {
        format!("{:.1} / {:.1} GB RAM", stats.ram_used_gb, stats.ram_total_gb)
    };
    let cpu_line = format!("CPU: {}% load", stats.cpu_pct.min(100));
    d2d.draw_text(&ram_line, tx, c1.y + 44.0, tw_meta, 18.0, 10.8, t.text_dim, false, TextAlign::Left, true);
    d2d.draw_text(&cpu_line, tx, c1.y + 62.0, tw_meta, 18.0, 10.8, t.text_dim, false, TextAlign::Left, true);

    let bhov = st.is_hovered(b_btn);
    let solid_bg = if st.home_boosting {
        t.solid_btn_bg.with_alpha(0.55)
    } else if bhov {
        t.solid_btn_bg.with_alpha(0.88)
    } else {
        t.solid_btn_bg
    };
    d2d.fill_rounded(b_btn.x, b_btn.y, b_btn.w, b_btn.h, 2.0, solid_bg);
    draw_small_icon(d2d, "rocket", b_btn.x + 19.0, b_btn.y + 16.0, t.solid_btn_fg);
    let blbl = if st.home_boosting { "Wait" } else { "Boost" };
    d2d.draw_text(blbl, b_btn.x + 28.0, b_btn.y, b_btn.w - 34.0, b_btn.h, 12.0, t.solid_btn_fg, true, TextAlign::Center, true);
    if !st.home_boosting {
        st.push_hit(b_btn, HitAction::HomeBoost);
    }

    // Right Half: Real Disk Cleanup (ring matching RAM/CPU + centered solid Clean button)
    d2d.fill_rounded(c2.x, c2.y, c2.w, c2.h, 3.0, t.surface_bg);
    d2d.stroke_rounded(c2.x, c2.y, c2.w, c2.h, 3.0, t.card_border, 1.0);

    let junk_bytes = stats.junk.total_bytes();
    let junk_ring_pct = if junk_bytes == 0 {
        0
    } else {
        // Scale visually against 1 GB safe-cache reference, keeping small junk clearly visible.
        (((junk_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) * 100.0).round() as u32).clamp(6, 100)
    };
    let jr_cx = c2.x + 38.0;
    let jr_cy = c2.y + 44.0;
    d2d.stroke_circle(jr_cx, jr_cy, r_rad, t.ring_track, 4.2);
    if junk_ring_pct > 0 {
        draw_gradient_ring(d2d, &t, jr_cx, jr_cy, r_rad, junk_ring_pct, 0.0, 4.2);
    }
    let ring_short = if junk_bytes == 0 {
        "0M".to_string()
    } else if junk_bytes >= 1024 * 1024 * 1024 {
        format!("{:.1}G", junk_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if junk_bytes >= 1024 * 1024 {
        format!("{}M", (junk_bytes / (1024 * 1024)).max(1))
    } else {
        format!("{}K", (junk_bytes / 1024).max(1))
    };
    d2d.draw_text(&ring_short, jr_cx - 22.0, jr_cy - 10.0, 44.0, 20.0, 10.8, t.text_bright, true, TextAlign::Center, true);
    d2d.draw_text("Junk", jr_cx - 24.0, jr_cy + 27.0, 48.0, 16.0, 10.2, t.text_dim, false, TextAlign::Center, true);

    let cl_btn = Rect::new(c2.x + c2.w - 102.0, c2.y + 37.0, 88.0, 32.0);
    let dtx = c2.x + 74.0;
    let dtw = (cl_btn.x - dtx - 8.0).max(80.0);
    let total_str = format_bytes_short(junk_bytes);
    let title_w = d2d.measure_text_w("Disk Cleanup", 12.8, true);
    d2d.draw_text("Disk Cleanup", dtx, c2.y + 22.0, title_w + 4.0, 20.0, 12.8, t.text_bright, true, TextAlign::Left, true);
    d2d.draw_text(&total_str, dtx + title_w + 10.0, c2.y + 22.0, (dtw - title_w - 10.0).max(40.0), 20.0, 11.8, sky, true, TextAlign::Left, true);
    let junk_sub = if !st.home_disk_note.is_empty() { st.home_disk_note.clone() } else { stats.junk.summary_line() };
    d2d.draw_text(&junk_sub, dtx, c2.y + 44.0, dtw, 18.0, 10.8, t.text_dim, false, TextAlign::Left, true);
    d2d.draw_text("Browser, Discord, Thumb & Temp", dtx, c2.y + 62.0, dtw, 18.0, 10.2, t.text_dim.with_alpha(0.75), false, TextAlign::Left, true);

    let chov = st.is_hovered(cl_btn);
    d2d.fill_rounded(cl_btn.x, cl_btn.y, cl_btn.w, cl_btn.h, 2.0, if chov { t.solid_btn_bg.with_alpha(0.88) } else { t.solid_btn_bg });
    draw_small_icon(d2d, "sparkles", cl_btn.x + 19.0, cl_btn.y + 16.0, t.solid_btn_fg);
    d2d.draw_text("Clean", cl_btn.x + 28.0, cl_btn.y, cl_btn.w - 34.0, cl_btn.h, 12.0, t.solid_btn_fg, true, TextAlign::Center, true);
    st.push_hit(cl_btn, HitAction::HomeCleanDisk);
    y += 122.0;

    // 2. Dedicated Edge Toolbar card with uniform 32x16 switches
    let tb_on = st.settings.circle_search.on_screen_trigger;
    let ah_on = st.settings.home.toolbar_auto_hide;
    let tb_r = Rect::new(x - 10.0, y, w + 20.0, 46.0);
    d2d.fill_rounded(tb_r.x, tb_r.y, tb_r.w, tb_r.h, 3.0, t.surface_bg);
    d2d.stroke_rounded(tb_r.x, tb_r.y, tb_r.w, tb_r.h, 3.0, t.card_border, 1.0);
    d2d.draw_text("Edge Toolbar", x + 4.0, tb_r.y + 6.0, 220.0, 18.0, 12.5, t.text_bright, true, TextAlign::Left, true);
    d2d.draw_text("Quick dock along your screen edge", x + 4.0, tb_r.y + 23.0, 260.0, 16.0, 10.8, t.text_dim, false, TextAlign::Left, true);

    let en_sw = Rect::new(tb_r.x + tb_r.w - 46.0, tb_r.y + 15.0, 32.0, 16.0);
    draw_switch(d2d, &t, en_sw, tb_on);
    d2d.draw_text("Enabled", en_sw.x - 54.0, tb_r.y, 46.0, tb_r.h, 11.5, t.text_muted, false, TextAlign::Right, true);
    st.push_hit(Rect::new(en_sw.x - 58.0, tb_r.y + 6.0, 96.0, 34.0), HitAction::HomeToggleToolbar);

    let sep_x = en_sw.x - 68.0;
    d2d.draw_line(sep_x, tb_r.y + 13.0, sep_x, tb_r.y + 33.0, t.divider, 1.0);

    let ah_alpha = if tb_on { 1.0 } else { 0.40 };
    let ah_sw = Rect::new(sep_x - 14.0 - 32.0, tb_r.y + 15.0, 32.0, 16.0);
    let mut ah_t = t.clone();
    ah_t.sw_off = t.sw_off.with_alpha(ah_alpha * (t.sw_off.a as f32 / 255.0));
    ah_t.sw_knob_off = t.sw_knob_off.with_alpha(ah_alpha);
    ah_t.sw_knob_on = t.sw_knob_on.with_alpha(ah_alpha);
    draw_switch(d2d, &ah_t, ah_sw, tb_on && ah_on);
    d2d.draw_text("Auto-hide", ah_sw.x - 64.0, tb_r.y, 56.0, tb_r.h, 11.5, t.text_muted.with_alpha(ah_alpha), false, TextAlign::Right, true);
    if tb_on {
        st.push_hit(Rect::new(ah_sw.x - 68.0, tb_r.y + 6.0, 106.0, 34.0), HitAction::HomeToggleAutoHide);
    }
    y += 58.0;

    // 3. Unified Toolbar Items card (Shortcuts | Quick Links | Apps & Folders)
    y = draw_section_label(d2d, &t, x, y, "Toolbar Items");
    let sc_list = st.settings.home.shortcuts.clone();
    let links = st.settings.home.quick_links.clone();
    let apps_len = st.settings.home.pinned_apps.len();
    let active_sub = st.home_sub_tab.min(2);

    let card_x = x - 10.0;
    let card_w = w + 20.0;
    let hdr_h = 46.0;
    let card_top = y;

    // Pre-compute body height cleanly so the outer card shell wraps snugly around the active tab content
    let body_top = card_top + hdr_h;
    let pad = 12.0;
    let body_h = match active_sub {
        0 => {
            if sc_list.is_empty() {
                40.0 + pad * 2.0
            } else {
                let rows = sc_list.len().div_ceil(4);
                rows as f32 * 40.0 + rows.saturating_sub(1) as f32 * 8.0 + pad * 2.0
            }
        }
        1 => {
            if links.is_empty() {
                44.0 + pad * 2.0
            } else {
                links.len() as f32 * 42.0 + pad * 2.0
            }
        }
        _ => {
            if apps_len == 0 {
                42.0 + pad * 2.0
            } else {
                let rows_used = apps_len.div_ceil(4);
                let avail_h = (st.content_clip.y + st.content_clip.h - body_top - pad * 2.0 - 8.0).max(40.0);
                let fit_rows = (((avail_h + 8.0) / 48.0).floor().max(2.0) as usize).min(rows_used);
                fit_rows as f32 * 40.0 + fit_rows.saturating_sub(1) as f32 * 8.0 + pad * 2.0
            }
        }
    };
    let card_h = hdr_h + body_h;
    d2d.fill_rounded(card_x, card_top, card_w, card_h, 3.0, t.surface_bg);
    d2d.stroke_rounded(card_x, card_top, card_w, card_h, 3.0, t.card_border, 1.0);
    d2d.draw_line(card_x, body_top - 0.5, card_x + card_w, body_top - 0.5, t.divider, 1.0);

    // Card header: segmented sub-tabs on LEFT
    let sub_labels = [
        (0u8, format!("Shortcuts · {}/{}", sc_list.len(), MAX_SHORTCUTS)),
        (1u8, format!("Quick Links · {}/{}", links.len(), MAX_QUICK_LINKS)),
        (2u8, format!("Apps & Folders · {apps_len}")),
    ];
    let mut widths = [0.0f32; 3];
    let mut total_seg_w = 8.0f32; // outer 2px*2 pad + 2px*2 gaps
    for (i, (_, lbl)) in sub_labels.iter().enumerate() {
        widths[i] = (d2d.measure_text_w(lbl, 11.2, active_sub == i as u8) + 20.0).ceil();
        total_seg_w += widths[i];
    }
    let seg_r = Rect::new(card_x + 12.0, card_top + 10.0, total_seg_w, 26.0);
    d2d.fill_rounded(seg_r.x, seg_r.y, seg_r.w, seg_r.h, 2.0, t.seg_bg);
    d2d.stroke_rounded(seg_r.x, seg_r.y, seg_r.w, seg_r.h, 2.0, t.divider, 1.0);
    let mut sx = seg_r.x + 2.0;
    for (i, (id, lbl)) in sub_labels.iter().enumerate() {
        let ir = Rect::new(sx, seg_r.y + 2.0, widths[i], 22.0);
        let is_act = active_sub == *id;
        let hov = st.is_hovered(ir);
        if is_act {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.5, t.ctrl_active);
            if t.is_light {
                d2d.stroke_rounded(ir.x, ir.y, ir.w, ir.h, 1.5, t.divider, 1.0);
            }
        } else if hov {
            d2d.fill_rounded(ir.x, ir.y, ir.w, ir.h, 1.5, t.row_hover);
        }
        let col = if is_act { t.accent } else if hov { t.text_bright } else { t.text_dim };
        d2d.draw_text(lbl, ir.x, ir.y, ir.w, ir.h, 11.2, col, is_act, TextAlign::Center, true);
        st.push_hit(ir, HitAction::HomeSetSubTab(*id));
        sx += widths[i] + 2.0;
    }

    // Card header: contextual action controls aligned on RIGHT
    let right_x = card_x + card_w - 12.0;
    let btn_y = card_top + 10.0;
    match active_sub {
        0 => {
            let add_r = Rect::new(right_x - 106.0, btn_y, 106.0, 26.0);
            if sc_list.len() < MAX_SHORTCUTS {
                draw_button(d2d, st, add_r, "+ Add shortcut", BtnStyle::Neutral, HitAction::HomeOpenAddShortcut);
            } else {
                let dis_bg = t.ctrl_bg.with_alpha((t.ctrl_bg.a as f32 / 255.0) * 0.55);
                d2d.fill_rounded(add_r.x, add_r.y, add_r.w, add_r.h, 2.0, dis_bg);
                d2d.stroke_rounded(add_r.x, add_r.y, add_r.w, add_r.h, 2.0, t.divider, 1.0);
                d2d.draw_text("+ Add shortcut", add_r.x, add_r.y, add_r.w, add_r.h, 11.2, t.text_dim.with_alpha(0.55), false, TextAlign::Center, true);
            }
        }
        1 => {
            let add_r = Rect::new(right_x - 86.0, btn_y, 86.0, 26.0);
            if links.len() < MAX_QUICK_LINKS {
                draw_button(d2d, st, add_r, "+ Add link", BtnStyle::Neutral, HitAction::HomeOpenAddLink);
            } else {
                let dis_bg = t.ctrl_bg.with_alpha((t.ctrl_bg.a as f32 / 255.0) * 0.55);
                d2d.fill_rounded(add_r.x, add_r.y, add_r.w, add_r.h, 2.0, dis_bg);
                d2d.stroke_rounded(add_r.x, add_r.y, add_r.w, add_r.h, 2.0, t.divider, 1.0);
                d2d.draw_text("+ Add link", add_r.x, add_r.y, add_r.w, add_r.h, 11.2, t.text_dim.with_alpha(0.55), false, TextAlign::Center, true);
            }
            let br_lbl = format!("{} ▾", crate::modules::smart_search::browser_label(&st.settings.home.browser));
            let br_w = (d2d.measure_text_w(&br_lbl, 11.2, false) + 20.0).max(78.0);
            draw_button(d2d, st, Rect::new(add_r.x - 8.0 - br_w, btn_y, br_w, 26.0), &br_lbl, BtnStyle::Neutral, HitAction::HomeCycleBrowser);
        }
        _ => {
            let add_r = Rect::new(right_x - 86.0, btn_y, 86.0, 26.0);
            draw_button(d2d, st, add_r, "+ Add app", BtnStyle::Neutral, HitAction::HomeOpenAddApp);
            let st_x = add_r.x - 8.0 - 76.0;
            let minus_r = Rect::new(st_x, btn_y, 24.0, 26.0);
            let val_r = Rect::new(st_x + 24.0, btn_y, 28.0, 26.0);
            let plus_r = Rect::new(st_x + 52.0, btn_y, 24.0, 26.0);
            d2d.fill_rounded(val_r.x, val_r.y, val_r.w, val_r.h, 0.0, t.seg_bg);
            d2d.stroke_rounded(st_x, btn_y, 76.0, 26.0, 2.0, t.divider, 1.0);
            let rail_vis = st.settings.home.apps_rail_visible.clamp(4, 12);
            d2d.draw_text(&format!("{rail_vis}"), val_r.x, val_r.y, val_r.w, val_r.h, 11.2, t.text_bright, true, TextAlign::Center, true);
            draw_button(d2d, st, minus_r, "−", BtnStyle::Neutral, HitAction::HomeStepAppsRail(-1));
            draw_button(d2d, st, plus_r, "+", BtnStyle::Neutral, HitAction::HomeStepAppsRail(1));
            d2d.draw_text("Rail max", st_x - 60.0, btn_y, 52.0, 26.0, 11.2, t.text_dim, false, TextAlign::Right, true);
        }
    }

    // Card body content
    let inner_x = card_x + pad;
    let inner_w = card_w - pad * 2.0;
    let inner_y = body_top + pad;
    match active_sub {
        0 => {
            st.apps_grid_rect = Rect::new(0.0, 0.0, 0.0, 0.0);
            st.apps_grid_max_scroll = 0.0;
            if sc_list.is_empty() {
                d2d.draw_text("No shortcuts added — click + Add shortcut.", inner_x, inner_y, inner_w, 40.0, 11.5, t.text_dim, false, TextAlign::Center, true);
            } else {
                let cols = 4usize;
                let tgap = 8.0;
                let tw_tile = (inner_w - tgap * (cols as f32 - 1.0)) / cols as f32;
                let th_tile = 40.0;
                for (idx, id) in sc_list.iter().enumerate() {
                    let col = idx % cols;
                    let row = idx / cols;
                    let tr = Rect::new(inner_x + col as f32 * (tw_tile + tgap), inner_y + row as f32 * (th_tile + tgap), tw_tile, th_tile);
                    let hov = st.is_hovered(tr);
                    d2d.fill_rounded(tr.x, tr.y, tr.w, tr.h, 2.0, if hov { t.ctrl_hover } else { t.row_hover });
                    d2d.stroke_rounded(tr.x, tr.y, tr.w, tr.h, 2.0, if hov { t.outer_border } else { t.card_border }, 1.0);
                    draw_ui_icon(d2d, st, id, tr.x + 19.0, tr.y + tr.h * 0.5, 18.0);
                    d2d.draw_text(shortcut_label(id), tr.x + 35.0, tr.y, tr.w - 54.0, tr.h, 11.4, t.text_bright, false, TextAlign::Left, true);
                    let rm_r = Rect::new(tr.x + tr.w - 20.0, tr.y + 4.0, 16.0, 16.0);
                    if id != "cts" && (hov || st.is_hovered(rm_r)) {
                        d2d.draw_text("×", rm_r.x, rm_r.y, rm_r.w, rm_r.h, 12.0, if st.is_hovered(rm_r) { t.danger } else { t.text_dim }, false, TextAlign::Center, true);
                        st.push_hit(rm_r, HitAction::HomeRemoveShortcut(id.clone()));
                    }
                    let body_r = if id == "cts" { tr } else { Rect::new(tr.x, tr.y, tr.w - 20.0, tr.h) };
                    st.push_hit(body_r, HitAction::HomeLaunchShortcut(id.clone()));
                }
            }
        }
        1 => {
            st.apps_grid_rect = Rect::new(0.0, 0.0, 0.0, 0.0);
            st.apps_grid_max_scroll = 0.0;
            if links.is_empty() {
                d2d.draw_text("No links pinned — add up to 3 quick links.", inner_x, inner_y, inner_w, 44.0, 11.5, t.text_dim, false, TextAlign::Center, true);
            } else {
                let mut ry = inner_y;
                for (i, lk) in links.iter().enumerate() {
                    let dom = extract_domain(&lk.url);
                    let row_r = Rect::new(inner_x, ry, inner_w, 42.0);
                    d2d.fill_rounded(row_r.x, row_r.y, row_r.w, row_r.h, 2.0, if st.is_hovered(row_r) { t.ctrl_hover } else { t.row_hover });
                    d2d.stroke_rounded(row_r.x, row_r.y, row_r.w, row_r.h, 2.0, t.card_border, 1.0);

                    let fr = Rect::new(row_r.x + 12.0, ry + 10.0, 22.0, 22.0);
                    if !st.favicon_bmps.contains_key(&dom) {
                        if let Some(bytes) = crate::modules::home_tools::load_cached_favicon(&dom) {
                            let bmp = d2d.decode_bitmap(&bytes, 24, 24);
                            st.favicon_bmps.insert(dom.clone(), bmp);
                        }
                    }
                    if let Some(Some(bmp)) = st.favicon_bmps.get(&dom) {
                        d2d.draw_bitmap(bmp, fr.x + 1.0, fr.y + 1.0, fr.w - 2.0, fr.h - 2.0);
                    } else {
                        d2d.fill_rounded(fr.x, fr.y, fr.w, fr.h, 2.0, t.ctrl_bg);
                        d2d.stroke_rounded(fr.x, fr.y, fr.w, fr.h, 2.0, t.divider, 1.0);
                        let ch = dom.chars().next().unwrap_or('?').to_ascii_uppercase().to_string();
                        d2d.draw_text(&ch, fr.x, fr.y, fr.w, fr.h, 10.5, t.text_bright, true, TextAlign::Center, true);
                    }
                    let lw = d2d.measure_text_w(&lk.label, 12.5, true);
                    d2d.draw_text(&lk.label, fr.x + 30.0, ry, lw + 8.0, 42.0, 12.5, t.text_bright, true, TextAlign::Left, true);
                    d2d.draw_text(&dom, fr.x + 38.0 + lw, ry, inner_w - 130.0 - lw, 42.0, 11.2, t.text_dim, false, TextAlign::Left, true);

                    let xr = Rect::new(row_r.x + row_r.w - 32.0, ry + 9.0, 24.0, 24.0);
                    let xhov = st.is_hovered(xr);
                    if xhov {
                        d2d.fill_rounded(xr.x, xr.y, xr.w, xr.h, 2.0, t.btn_danger_hover());
                    }
                    d2d.draw_text("×", xr.x, xr.y, xr.w, xr.h, 14.5, if xhov { t.danger } else { t.text_dim }, false, TextAlign::Center, true);
                    st.push_hit(xr, HitAction::HomeRemoveLink(i));
                    st.push_hit(Rect::new(row_r.x, row_r.y, row_r.w - 36.0, row_r.h), HitAction::HomeOpenLink(lk.url.clone()));
                    ry += 42.0;
                }
            }
        }
        _ => {
            apps_ui::draw_apps_grid(d2d, st, inner_x, inner_y, inner_w, body_h - pad * 2.0);
        }
    }

    card_top + card_h + 10.0
}

pub(super) fn draw_add_shortcut_modal(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    use crate::modules::home_tools::BUILTIN_SHORTCUTS;
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, win_w, win_h, Rgba::rgba(0, 0, 0, 165));
    let avail: Vec<(&str, &str)> = BUILTIN_SHORTCUTS
        .iter()
        .copied()
        .filter(|(id, _)| !st.settings.home.shortcuts.iter().any(|s| s == id))
        .collect();
    let rows = avail.len().max(1).div_ceil(2) as f32;
    let mw = 390.0;
    let mh = 96.0 + rows * 38.0;
    let mx = (win_w - mw) * 0.5;
    let my = (win_h - mh) * 0.5;
    d2d.fill_rounded(mx, my, mw, mh, 2.0, t.modal_bg);
    d2d.stroke_rounded(mx, my, mw, mh, 2.0, t.focus_line, 1.0);
    d2d.draw_text("Add Shortcut", mx + 18.0, my + 14.0, mw - 36.0, 22.0, 13.5, t.text_bright, true, TextAlign::Left, true);

    if avail.is_empty() {
        d2d.draw_text("All built-in shortcuts are already added.", mx + 18.0, my + 48.0, mw - 36.0, 28.0, 11.8, t.text_dim, false, TextAlign::Center, true);
    } else {
        let bw = (mw - 44.0) * 0.5;
        for (i, (id, lbl)) in avail.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let r = Rect::new(mx + 18.0 + col as f32 * (bw + 8.0), my + 48.0 + row as f32 * 38.0, bw, 30.0);
            draw_icon_button(d2d, st, r, id, lbl, HitAction::HomeAddShortcut((*id).to_string()));
        }
    }
    draw_button(d2d, st, Rect::new(mx + mw - 86.0, my + mh - 36.0, 68.0, 24.0), "Close", BtnStyle::Neutral, HitAction::HomeCloseModal);
}

pub(super) fn draw_add_link_modal(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    use crate::modules::home_tools::MAX_QUICK_LINKS;
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, win_w, win_h, Rgba::rgba(0, 0, 0, 165));
    let mw = 380.0;
    let mh = 196.0;
    let mx = (win_w - mw) * 0.5;
    let my = (win_h - mh) * 0.5;
    d2d.fill_rounded(mx, my, mw, mh, 2.0, t.modal_bg);
    d2d.stroke_rounded(mx, my, mw, mh, 2.0, t.focus_line, 1.0);
    d2d.draw_text(&format!("Add Quick Link ({}/{MAX_QUICK_LINKS})", st.settings.home.quick_links.len()), mx + 18.0, my + 14.0, mw - 36.0, 22.0, 13.5, t.text_bright, true, TextAlign::Left, true);
    d2d.draw_text("Name", mx + 18.0, my + 44.0, mw - 36.0, 16.0, 11.0, t.text_dim, false, TextAlign::Left, true);
    draw_input(d2d, st, Rect::new(mx + 18.0, my + 62.0, mw - 36.0, 26.0), &st.link_label_in.clone(), "Name", st.focus == TextFocus::LinkLabel, HitAction::FocusInput(TextFocus::LinkLabel));
    d2d.draw_text("URL", mx + 18.0, my + 96.0, mw - 36.0, 16.0, 11.0, t.text_dim, false, TextAlign::Left, true);
    draw_input(d2d, st, Rect::new(mx + 18.0, my + 114.0, mw - 36.0, 26.0), &st.link_url_in.clone(), "URL (Ctrl+V or right-click to paste)", st.focus == TextFocus::LinkUrl, HitAction::FocusInput(TextFocus::LinkUrl));
    draw_button(d2d, st, Rect::new(mx + mw - 166.0, my + mh - 38.0, 68.0, 25.0), "Cancel", BtnStyle::Neutral, HitAction::HomeCloseModal);
    draw_button(d2d, st, Rect::new(mx + mw - 90.0, my + mh - 38.0, 72.0, 25.0), "Add", BtnStyle::Accent, HitAction::HomeSaveLink);
}

pub(super) fn draw_add_app_modal(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    apps_ui::draw_add_app_modal(d2d, st, win_w, win_h);
}
