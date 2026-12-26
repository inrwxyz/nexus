//! Home dashboard tab & shortcut/quick-link/apps modals.

#[path = "home_apps.rs"]
mod apps_ui;

use super::widgets::{
    draw_button, draw_gradient_ring, draw_icon_button, draw_input, draw_small_icon, draw_ui_icon,
    BtnStyle,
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

    // 2. Shortcuts section — no toggle; + Add shortcut aligned cleanly on LEFT
    let sc_list = st.settings.home.shortcuts.clone();
    let add_sc_r = Rect::new(x - 10.0, y, 108.0, 24.0);
    if sc_list.len() < MAX_SHORTCUTS {
        draw_button(d2d, st, add_sc_r, "+ Add shortcut", BtnStyle::Neutral, HitAction::HomeOpenAddShortcut);
    } else {
        d2d.fill_rounded(add_sc_r.x, add_sc_r.y, add_sc_r.w, add_sc_r.h, 2.0, t.surface_bg.with_alpha(0.6));
        d2d.stroke_rounded(add_sc_r.x, add_sc_r.y, add_sc_r.w, add_sc_r.h, 2.0, t.divider, 1.0);
        d2d.draw_text("+ Add shortcut", add_sc_r.x, add_sc_r.y, add_sc_r.w, add_sc_r.h, 11.0, t.text_dim.with_alpha(0.65), false, TextAlign::Center, true);
    }
    d2d.draw_text(&format!("Shortcuts   {} / {}", sc_list.len(), MAX_SHORTCUTS), add_sc_r.x + add_sc_r.w + 12.0, y, 220.0, 24.0, 12.0, t.text_dim, true, TextAlign::Left, true);
    y += 32.0;

    let cols = 4usize;
    let tgap = 8.0;
    let tw_tile = (w + 20.0 - tgap * (cols as f32 - 1.0)) / cols as f32;
    let th_tile = 38.0;
    for (idx, id) in sc_list.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let tr = Rect::new(x - 10.0 + col as f32 * (tw_tile + tgap), y + row as f32 * (th_tile + tgap), tw_tile, th_tile);
        let hov = st.is_hovered(tr);
        d2d.fill_rounded(tr.x, tr.y, tr.w, tr.h, 3.0, if hov { t.row_hover } else { t.surface_bg });
        d2d.stroke_rounded(tr.x, tr.y, tr.w, tr.h, 3.0, if hov { t.outer_border } else { t.card_border }, 1.0);
        draw_ui_icon(d2d, st, id, tr.x + 19.0, tr.y + tr.h * 0.5, 18.0);
        d2d.draw_text(shortcut_label(id), tr.x + 35.0, tr.y, tr.w - 54.0, tr.h, 11.3, t.text_bright, false, TextAlign::Left, true);
        let rm_r = Rect::new(tr.x + tr.w - 20.0, tr.y + 4.0, 16.0, 16.0);
        if id != "cts" && (hov || st.is_hovered(rm_r)) {
            d2d.draw_text("×", rm_r.x, rm_r.y, rm_r.w, rm_r.h, 12.0, if st.is_hovered(rm_r) { t.danger } else { t.text_dim }, false, TextAlign::Center, true);
            st.push_hit(rm_r, HitAction::HomeRemoveShortcut(id.clone()));
        }
        let body_r = if id == "cts" { tr } else { Rect::new(tr.x, tr.y, tr.w - 20.0, tr.h) };
        st.push_hit(body_r, HitAction::HomeLaunchShortcut(id.clone()));
    }
    let rows_used = if sc_list.is_empty() { 0 } else { sc_list.len().div_ceil(cols) };
    y += rows_used as f32 * (th_tile + tgap) + 14.0;

    // 3. Quick Links section (moved ABOVE Apps & Folders, NO toggle; [+ Add link] [Browser ▾] grouped on LEFT)
    let links = st.settings.home.quick_links.clone();
    let add_lk_r = Rect::new(x - 10.0, y, 92.0, 24.0);
    if links.len() < MAX_QUICK_LINKS {
        draw_button(d2d, st, add_lk_r, "+ Add link", BtnStyle::Neutral, HitAction::HomeOpenAddLink);
    } else {
        d2d.fill_rounded(add_lk_r.x, add_lk_r.y, add_lk_r.w, add_lk_r.h, 2.0, t.surface_bg.with_alpha(0.6));
        d2d.stroke_rounded(add_lk_r.x, add_lk_r.y, add_lk_r.w, add_lk_r.h, 2.0, t.divider, 1.0);
        d2d.draw_text("+ Add link", add_lk_r.x, add_lk_r.y, add_lk_r.w, add_lk_r.h, 11.0, t.text_dim.with_alpha(0.65), false, TextAlign::Center, true);
    }
    let br_lbl = format!("{} ▾", crate::modules::smart_search::browser_label(&st.settings.home.browser));
    let br_w = (d2d.measure_text_w(&br_lbl, 11.0, false) + 18.0).max(74.0);
    let br_r = Rect::new(add_lk_r.x + add_lk_r.w + 6.0, y, br_w, 24.0);
    draw_button(d2d, st, br_r, &br_lbl, BtnStyle::Neutral, HitAction::HomeCycleBrowser);
    d2d.draw_text(&format!("Quick Links   {} / {}", links.len(), MAX_QUICK_LINKS), br_r.x + br_r.w + 12.0, y, 220.0, 24.0, 12.0, t.text_dim, true, TextAlign::Left, true);
    y += 32.0;

    if links.is_empty() {
        let er = Rect::new(x - 10.0, y, w + 20.0, 38.0);
        d2d.fill_rounded(er.x, er.y, er.w, er.h, 3.0, t.surface_bg);
        d2d.stroke_rounded(er.x, er.y, er.w, er.h, 3.0, t.card_border, 1.0);
        d2d.draw_text("No links pinned — up to 3 quick links.", er.x, er.y, er.w, er.h, 11.3, t.text_dim, false, TextAlign::Center, true);
        y += 50.0;
    } else {
        for (i, lk) in links.iter().enumerate() {
            let dom = extract_domain(&lk.url);
            let row_y = y;
            let row_r = Rect::new(x - 10.0, y, w + 20.0, 40.0);
            d2d.fill_rect(row_r.x, row_r.y, row_r.w, row_r.h, t.surface_bg);
            if st.is_hovered(row_r) {
                d2d.fill_rect(row_r.x, row_r.y, row_r.w, row_r.h, t.row_hover);
            }
            d2d.draw_line(row_r.x, row_r.y + row_r.h - 0.5, row_r.x + row_r.w, row_r.y + row_r.h - 0.5, t.divider, 1.0);

            let fr = Rect::new(row_r.x + 12.0, row_y + 9.0, 22.0, 22.0);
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
            d2d.draw_text(&lk.label, fr.x + 30.0, row_y, lw + 8.0, 40.0, 12.5, t.text_bright, true, TextAlign::Left, true);
            d2d.draw_text(&dom, fr.x + 38.0 + lw, row_y, w - 130.0 - lw, 40.0, 11.2, t.text_dim, false, TextAlign::Left, true);

            let xr = Rect::new(row_r.x + row_r.w - 32.0, row_y + 8.0, 24.0, 24.0);
            let xhov = st.is_hovered(xr);
            if xhov {
                d2d.fill_rounded(xr.x, xr.y, xr.w, xr.h, 2.0, t.ctrl_hover);
            }
            d2d.draw_text("×", xr.x, xr.y, xr.w, xr.h, 14.5, if xhov { t.danger } else { t.text_dim }, false, TextAlign::Center, true);
            st.push_hit(xr, HitAction::HomeRemoveLink(i));
            st.push_hit(Rect::new(row_r.x, row_r.y, row_r.w - 36.0, row_r.h), HitAction::HomeOpenLink(lk.url.clone()));
            y += 40.0;
        }
        y += 14.0;
    }

    // 4. Apps & Folders (at BOTTOM, NO toggle, unlimited, fixed-height scrollbar-free wheel scroll)
    apps_ui::draw_apps_section(d2d, st, x, y, w)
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
