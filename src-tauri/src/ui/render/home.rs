//! Home dashboard tab & shortcut/quick-link/apps modals.

#[path = "home_apps.rs"]
mod apps_ui;

use super::widgets::{
    draw_button, draw_gradient_ring, draw_icon_button, draw_input, draw_switch, draw_ui_icon,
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
    let temp_str = format_bytes_short(stats.temp_bytes);

    // 1. PC Boost & System Health Card
    let card = Rect::new(x - 10.0, y, w + 20.0, 86.0);
    d2d.fill_rounded(card.x, card.y, card.w, card.h, 2.0, t.surface_bg);
    d2d.stroke_rounded(card.x, card.y, card.w, card.h, 2.0, t.card_border, 1.0);

    let ring_cx = card.x + 48.0;
    let ring_cy = card.y + card.h * 0.5;
    let ring_r = 26.0;
    d2d.stroke_circle(ring_cx, ring_cy, ring_r, t.ring_track, 4.5);

    let (disp_pct, spin_off, ring_sw, pulse_ring) = if st.home_boosting {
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
        (p.round().clamp(0.0, 100.0) as u32, ease * std::f32::consts::TAU * 2.0, 4.5 + s * 1.6, s)
    } else {
        (stats.ram_pct.min(100), 0.0, 4.5, 0.0)
    };

    if pulse_ring > 0.02 {
        d2d.fill_circle(ring_cx, ring_cy, ring_r + 2.0, t.ring_s1.with_alpha(pulse_ring * 0.16));
    }
    let pct = disp_pct.min(100);
    if pct > 0 {
        draw_gradient_ring(d2d, &t, ring_cx, ring_cy, ring_r, pct, spin_off, ring_sw);
    }
    d2d.draw_text(&format!("{pct}%"), ring_cx - 26.0, ring_cy - 12.0, 52.0, 24.0, 14.0, t.text_bright, true, TextAlign::Center, true);

    let tx = ring_cx + 46.0;
    d2d.draw_text("System Memory & Temp", tx, card.y + 19.0, w - 220.0, 22.0, 13.5, t.text_bright, true, TextAlign::Left, true);
    let meta = if st.home_boosting {
        "Trimming working sets & cleaning temporary files…".to_string()
    } else {
        format!(
            "Memory: {}% ({:.1}/{:.1} GB)    CPU: {}%    Junk/Temp: {}",
            stats.ram_pct, stats.ram_used_gb, stats.ram_total_gb, stats.cpu_pct, temp_str
        )
    };
    d2d.draw_text(&meta, tx, card.y + 44.0, w - 220.0, 20.0, 11.5, t.text_dim, false, TextAlign::Left, true);

    let b_btn = Rect::new(card.x + card.w - 114.0, card.y + 28.0, 96.0, 30.0);
    let bhov = st.is_hovered(b_btn);
    let solid_bg = if st.home_boosting {
        t.solid_btn_bg.with_alpha(0.55)
    } else if bhov {
        t.solid_btn_bg.with_alpha(0.88)
    } else {
        t.solid_btn_bg
    };
    d2d.fill_rounded(b_btn.x, b_btn.y, b_btn.w, b_btn.h, 2.0, solid_bg);
    draw_ui_icon(d2d, st, "bolt", b_btn.x + 21.0, b_btn.y + 16.0, 15.0);
    let blbl = if st.home_boosting { "Cleaning" } else { "Boost" };
    d2d.draw_text(blbl, b_btn.x + 28.0, b_btn.y, b_btn.w - 34.0, b_btn.h, 12.0, t.solid_btn_fg, true, TextAlign::Center, true);
    if !st.home_boosting {
        st.push_hit(b_btn, HitAction::HomeBoost);
    }
    y += 98.0;

    // 2. Two-column row: Disk Cleanup & Storage Checkup
    let gap = 10.0;
    let cw = (w + 20.0 - gap) * 0.5;
    let c1 = Rect::new(x - 10.0, y, cw, 74.0);
    let c2 = Rect::new(c1.x + cw + gap, y, cw, 74.0);

    d2d.fill_rounded(c1.x, c1.y, c1.w, c1.h, 2.0, t.surface_bg);
    d2d.stroke_rounded(c1.x, c1.y, c1.w, c1.h, 2.0, t.card_border, 1.0);
    let ico1 = Rect::new(c1.x + 14.0, c1.y + 16.0, 30.0, 30.0);
    d2d.fill_rounded(ico1.x, ico1.y, ico1.w, ico1.h, 4.0, t.ctrl_bg);
    d2d.stroke_rounded(ico1.x, ico1.y, ico1.w, ico1.h, 4.0, t.divider, 1.0);
    draw_ui_icon(d2d, st, "trash", ico1.x + 15.0, ico1.y + 15.0, 20.0);
    d2d.draw_text("Disk Cleanup", ico1.x + 40.0, c1.y + 14.0, c1.w - 158.0, 20.0, 12.5, t.text_bright, true, TextAlign::Left, true);
    let junk_sub = if !st.home_disk_note.is_empty() { st.home_disk_note.clone() } else { stats.junk.summary_line() };
    d2d.draw_text(&junk_sub, ico1.x + 40.0, c1.y + 34.0, c1.w - 158.0, 18.0, 10.6, t.text_dim, false, TextAlign::Left, true);
    draw_icon_button(d2d, st, Rect::new(c1.x + c1.w - 102.0, c1.y + 20.0, 88.0, 25.0), "broom", "Clean", HitAction::HomeCleanDisk);

    d2d.fill_rounded(c2.x, c2.y, c2.w, c2.h, 2.0, t.surface_bg);
    d2d.stroke_rounded(c2.x, c2.y, c2.w, c2.h, 2.0, t.card_border, 1.0);
    let ico2 = Rect::new(c2.x + 14.0, c2.y + 12.0, 30.0, 30.0);
    d2d.fill_rounded(ico2.x, ico2.y, ico2.w, ico2.h, 4.0, t.ctrl_bg);
    d2d.stroke_rounded(ico2.x, ico2.y, ico2.w, ico2.h, 4.0, t.divider, 1.0);
    draw_ui_icon(d2d, st, "drive", ico2.x + 15.0, ico2.y + 15.0, 20.0);
    d2d.draw_text("Storage Checkup", ico2.x + 40.0, c2.y + 11.0, c2.w - 164.0, 20.0, 12.5, t.text_bright, true, TextAlign::Left, true);
    let dsub = if !st.home_storage_note.is_empty() {
        st.home_storage_note.clone()
    } else {
        format!("C: {:.1} / {:.1} GB ({}%)", stats.disk_used_gb, stats.disk_total_gb, stats.disk_pct)
    };
    d2d.draw_text(&dsub, ico2.x + 40.0, c2.y + 30.0, c2.w - 164.0, 18.0, 11.0, t.text_dim, false, TextAlign::Left, true);
    draw_icon_button(d2d, st, Rect::new(c2.x + c2.w - 102.0, c2.y + 16.0, 88.0, 25.0), "check", "Checkup", HitAction::HomeStorageCheckup);
    let bar_x = c2.x + 14.0;
    let bar_y = c2.y + 56.0;
    let bar_w = c2.w - 28.0;
    d2d.fill_rect(bar_x, bar_y, bar_w, 4.0, t.ctrl_bg);
    d2d.fill_rect(bar_x, bar_y, bar_w * (stats.disk_pct.min(100) as f32 / 100.0), 4.0, t.accent);
    y += 90.0;

    // 3. Shortcuts section (4-column uniform grid matching Apps & Folders)
    let sc_list = st.settings.home.shortcuts.clone();
    d2d.draw_text(&format!("Shortcuts   {} / {}", sc_list.len(), MAX_SHORTCUTS), x - 10.0, y, 240.0, 25.0, 12.0, t.text_dim, true, TextAlign::Left, true);
    let add_sc_r = Rect::new(x + w + 10.0 - 116.0, y, 116.0, 25.0);
    if sc_list.len() < MAX_SHORTCUTS {
        draw_button(d2d, st, add_sc_r, "+ Add shortcut", BtnStyle::Neutral, HitAction::HomeOpenAddShortcut);
    } else {
        d2d.fill_rounded(add_sc_r.x, add_sc_r.y, add_sc_r.w, add_sc_r.h, 2.0, t.surface_bg.with_alpha(0.6));
        d2d.stroke_rounded(add_sc_r.x, add_sc_r.y, add_sc_r.w, add_sc_r.h, 2.0, t.divider, 1.0);
        d2d.draw_text("+ Add shortcut", add_sc_r.x, add_sc_r.y, add_sc_r.w, add_sc_r.h, 11.0, t.text_dim.with_alpha(0.65), false, TextAlign::Center, true);
    }
    y += 33.0;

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
    y += rows_used as f32 * (th_tile + tgap) + 12.0;

    // 3b. Apps & Folders (max 12, powers the Edge Toolbar Apps Slim Rail)
    y = apps_ui::draw_apps_section(d2d, st, x, y, w);

    // 4. Quick Links section — master toggle sits first; when OFF everything below & beside hides cleanly.
    let ql_on = st.settings.home.quick_links_enabled;
    let links = st.settings.home.quick_links.clone();
    let sw_r = Rect::new(x - 10.0, y + 4.5, 32.0, 16.0);
    draw_switch(d2d, &t, sw_r, ql_on);
    st.push_hit(sw_r, HitAction::HomeToggleQuickLinks);
    let ql_title = if ql_on {
        format!("Quick Links   {} / {}", links.len(), MAX_QUICK_LINKS)
    } else {
        "Quick Links".to_string()
    };
    d2d.draw_text(&ql_title, sw_r.x + sw_r.w + 10.0, y, 240.0, 25.0, 12.0, t.text_dim, true, TextAlign::Left, true);

    if ql_on {
        let br_lbl = format!("{} ▾", crate::modules::smart_search::browser_label(&st.settings.home.browser));
        let br_w = (d2d.measure_text_w(&br_lbl, 11.0, false) + 20.0).max(82.0);
        let br_r = Rect::new(x + w + 10.0 - br_w, y, br_w, 25.0);
        let add_lk_r = Rect::new(br_r.x - 8.0 - 116.0, y, 116.0, 25.0);
        if links.len() < MAX_QUICK_LINKS {
            draw_button(d2d, st, add_lk_r, "+ Add link", BtnStyle::Neutral, HitAction::HomeOpenAddLink);
        } else {
            d2d.fill_rounded(add_lk_r.x, add_lk_r.y, add_lk_r.w, add_lk_r.h, 2.0, t.surface_bg.with_alpha(0.6));
            d2d.stroke_rounded(add_lk_r.x, add_lk_r.y, add_lk_r.w, add_lk_r.h, 2.0, t.divider, 1.0);
            d2d.draw_text("+ Add link", add_lk_r.x, add_lk_r.y, add_lk_r.w, add_lk_r.h, 11.0, t.text_dim.with_alpha(0.65), false, TextAlign::Center, true);
        }
        draw_button(d2d, st, br_r, &br_lbl, BtnStyle::Neutral, HitAction::HomeCycleBrowser);
        y += 33.0;
    } else {
        y += 30.0;
    }

    if ql_on {
        if links.is_empty() {
            let er = Rect::new(x - 10.0, y, w + 20.0, 44.0);
            d2d.fill_rounded(er.x, er.y, er.w, er.h, 2.0, t.surface_bg);
            d2d.stroke_rounded(er.x, er.y, er.w, er.h, 2.0, t.card_border, 1.0);
            d2d.draw_text("No links pinned — click + Add link (up to 3).", er.x, er.y, er.w, er.h, 11.5, t.text_dim, false, TextAlign::Center, true);
            y += 50.0;
        } else {
            for (i, lk) in links.iter().enumerate() {
                let dom = extract_domain(&lk.url);
                let row_y = y;
                let row_r = Rect::new(x - 10.0, y, w + 20.0, 42.0);
                d2d.fill_rect(row_r.x, row_r.y, row_r.w, row_r.h, t.surface_bg);
                if st.is_hovered(row_r) {
                    d2d.fill_rect(row_r.x, row_r.y, row_r.w, row_r.h, t.row_hover);
                }
                d2d.draw_line(row_r.x, row_r.y + row_r.h - 0.5, row_r.x + row_r.w, row_r.y + row_r.h - 0.5, t.divider, 1.0);

                let fr = Rect::new(row_r.x + 12.0, row_y + 10.0, 22.0, 22.0);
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
                d2d.draw_text(&lk.label, fr.x + 30.0, row_y, lw + 8.0, 42.0, 12.5, t.text_bright, true, TextAlign::Left, true);
                d2d.draw_text(&dom, fr.x + 38.0 + lw, row_y, w - 130.0 - lw, 42.0, 11.2, t.text_dim, false, TextAlign::Left, true);

                let xr = Rect::new(row_r.x + row_r.w - 32.0, row_y + 9.0, 24.0, 24.0);
                let xhov = st.is_hovered(xr);
                if xhov {
                    d2d.fill_rounded(xr.x, xr.y, xr.w, xr.h, 2.0, t.ctrl_hover);
                }
                d2d.draw_text("×", xr.x, xr.y, xr.w, xr.h, 14.5, if xhov { t.danger } else { t.text_dim }, false, TextAlign::Center, true);
                st.push_hit(xr, HitAction::HomeRemoveLink(i));
                st.push_hit(Rect::new(row_r.x, row_r.y, row_r.w - 36.0, row_r.h), HitAction::HomeOpenLink(lk.url.clone()));
                y += 42.0;
            }
        }
    }
    y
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
