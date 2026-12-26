//! Home "Apps & Folders" pinned list section + Install/Path picker modal (max 12).

use super::super::widgets::{draw_button, draw_input, draw_ui_icon, BtnStyle};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{HitAction, Rect, TextFocus, UiState};
use crate::ui::theme::Rgba;

pub(super) fn draw_app_icon(d2d: &mut D2d, st: &mut UiState, path: &str, is_folder: bool, cx: f32, cy: f32, sz: f32) {
    if let Some(Some(bmp)) = st.app_icon_bmps.get(path) {
        d2d.draw_bitmap(bmp, (cx - sz * 0.5).round(), (cy - sz * 0.5).round(), sz, sz);
        return;
    }
    if !st.app_icon_bmps.contains_key(path) && st.app_icon_pending.insert(path.to_string()) {
        crate::ui::window::request_app_icon(path.to_string());
    }
    let fallback = if is_folder { "folder" } else { "apps" };
    draw_ui_icon(d2d, st, fallback, cx, cy, sz);
}

pub(super) fn draw_apps_section(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let items = st.settings.home.pinned_apps.clone();

    // No toggle; [+ Add app] + rail visible stepper [- 8 +] aligned cleanly on LEFT.
    let add_r = Rect::new(x - 10.0, y, 88.0, 24.0);
    draw_button(d2d, st, add_r, "+ Add app", BtnStyle::Neutral, HitAction::HomeOpenAddApp);

    let rail_vis = st.settings.home.apps_rail_visible.clamp(4, 12);
    let sx = add_r.x + add_r.w + 8.0;
    let minus_r = Rect::new(sx, y, 22.0, 24.0);
    let val_r = Rect::new(sx + 23.0, y, 28.0, 24.0);
    let plus_r = Rect::new(sx + 52.0, y, 22.0, 24.0);
    d2d.fill_rounded(val_r.x, val_r.y, val_r.w, val_r.h, 2.0, t.surface_bg);
    d2d.stroke_rounded(val_r.x, val_r.y, val_r.w, val_r.h, 2.0, t.card_border, 1.0);
    d2d.draw_text(&format!("{rail_vis}"), val_r.x, val_r.y, val_r.w, val_r.h, 11.0, t.text_bright, true, TextAlign::Center, true);
    draw_button(d2d, st, minus_r, "−", BtnStyle::Neutral, HitAction::HomeStepAppsRail(-1));
    draw_button(d2d, st, plus_r, "+", BtnStyle::Neutral, HitAction::HomeStepAppsRail(1));

    let title = if st.apps_grid_max_scroll > 0.0 || items.len() > 12 {
        format!("Apps & Folders   {}   ·  Rail max {rail_vis}  ·  Scroll for more", items.len())
    } else {
        format!("Apps & Folders   {}   ·  Rail max {rail_vis}", items.len())
    };
    d2d.draw_text(&title, plus_r.x + plus_r.w + 12.0, y, 420.0, 24.0, 12.0, t.text_dim, true, TextAlign::Left, true);
    y += 32.0;

    if items.is_empty() {
        st.apps_grid_rect = Rect::new(0.0, 0.0, 0.0, 0.0);
        st.apps_grid_max_scroll = 0.0;
        st.apps_grid_scroll = 0.0;
        let er = Rect::new(x - 10.0, y, w + 20.0, 40.0);
        d2d.fill_rounded(er.x, er.y, er.w, er.h, 3.0, t.surface_bg);
        d2d.stroke_rounded(er.x, er.y, er.w, er.h, 3.0, t.card_border, 1.0);
        d2d.draw_text(
            "No apps or folders pinned — click + Add app.",
            er.x,
            er.y,
            er.w,
            er.h,
            11.5,
            t.text_dim,
            false,
            TextAlign::Center,
            true,
        );
        return y + 48.0;
    }

    let cols = 4usize;
    let gap = 8.0;
    let tw = (w + 20.0 - gap * (cols as f32 - 1.0)) / cols as f32;
    let th = 38.0;
    let rows_used = items.len().div_ceil(cols);
    let total_h = rows_used as f32 * th + rows_used.saturating_sub(1) as f32 * gap;
    // Show exact full rows filling cleanly down to the bottom bar padding (never slice a row in half at rest).
    let avail_h = (st.content_clip.y + st.content_clip.h - y - 12.0).max(th);
    let fit_rows = (((avail_h + gap) / (th + gap)).floor().max(2.0) as usize).min(rows_used);
    let vp_h = fit_rows as f32 * th + fit_rows.saturating_sub(1) as f32 * gap;
    let vp = Rect::new(x - 10.0, y, w + 20.0, vp_h);
    let max_sc = (total_h - vp_h).max(0.0);
    st.apps_grid_rect = vp;
    st.apps_grid_max_scroll = max_sc;
    st.apps_grid_scroll = st.apps_grid_scroll.clamp(0.0, max_sc);
    let scroll = st.apps_grid_scroll;

    d2d.push_clip(vp.x - 1.0, vp.y - 1.0, vp.w + 2.0, vp.h + 2.0);
    for (idx, item) in items.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let tr = Rect::new(
            x - 10.0 + col as f32 * (tw + gap),
            y + row as f32 * (th + gap) - scroll,
            tw,
            th,
        );
        if tr.y + tr.h < vp.y - 2.0 || tr.y > vp.y + vp.h + 2.0 {
            continue;
        }
        let hov = st.is_hovered(tr) && vp.contains(st.mx, st.my);
        d2d.fill_rounded(tr.x, tr.y, tr.w, tr.h, 3.0, if hov { t.row_hover } else { t.surface_bg });
        d2d.stroke_rounded(tr.x, tr.y, tr.w, tr.h, 3.0, if hov { t.outer_border } else { t.card_border }, 1.0);
        draw_app_icon(d2d, st, &item.path, item.is_folder, tr.x + 19.0, tr.y + tr.h * 0.5, 18.0);
        d2d.draw_text(&item.label, tr.x + 35.0, tr.y, tr.w - 54.0, tr.h, 11.3, t.text_bright, false, TextAlign::Left, true);

        // Clip interactive hit rectangles strictly inside the visible viewport so scrolled tiles never steal clicks.
        let hit_top = tr.y.max(vp.y);
        let hit_bot = (tr.y + tr.h).min(vp.y + vp.h);
        if hit_bot > hit_top {
            let rm_r = Rect::new(tr.x + tr.w - 20.0, tr.y + 4.0, 16.0, 16.0);
            if hov || (st.is_hovered(rm_r) && vp.contains(st.mx, st.my)) {
                d2d.draw_text("×", rm_r.x, rm_r.y, rm_r.w, rm_r.h, 12.0, if st.is_hovered(rm_r) { t.danger } else { t.text_dim }, false, TextAlign::Center, true);
                let rm_top = rm_r.y.max(vp.y);
                let rm_bot = (rm_r.y + rm_r.h).min(vp.y + vp.h);
                if rm_bot > rm_top {
                    st.push_hit(Rect::new(rm_r.x, rm_top, rm_r.w, rm_bot - rm_top), HitAction::HomeRemovePinnedApp(idx));
                }
            }
            st.push_hit(Rect::new(tr.x, hit_top, tr.w - 20.0, hit_bot - hit_top), HitAction::HomeLaunchPinnedApp(idx));
        }
    }
    d2d.pop_clip();
    y + vp_h + 10.0
}

pub(super) fn draw_add_app_modal(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, win_w, win_h, Rgba::rgba(0, 0, 0, 170));
    let mw = 440.0_f32.min(win_w - 36.0);
    let mh = 368.0_f32.min(win_h - 48.0);
    let mx = (win_w - mw) * 0.5;
    let my = (win_h - mh) * 0.5;
    d2d.fill_rounded(mx, my, mw, mh, 4.0, t.modal_bg);
    d2d.stroke_rounded(mx, my, mw, mh, 4.0, t.focus_line, 1.0);

    d2d.draw_text(
        &format!("Add App or Folder ({} pinned)", st.settings.home.pinned_apps.len()),
        mx + 18.0,
        my + 12.0,
        mw - 36.0,
        22.0,
        13.5,
        t.text_bright,
        true,
        TextAlign::Left,
        true,
    );

    // Tab switcher: Installed Apps | Paste Path
    let tab_y = my + 42.0;
    let tw = (mw - 42.0) * 0.5;
    let tab0 = Rect::new(mx + 18.0, tab_y, tw, 26.0);
    let tab1 = Rect::new(tab0.x + tw + 6.0, tab_y, tw, 26.0);
    draw_button(
        d2d,
        st,
        tab0,
        "Installed Apps",
        if st.home_app_modal_tab == 0 { BtnStyle::Accent } else { BtnStyle::Neutral },
        HitAction::HomeSwitchAppModalTab(0),
    );
    draw_button(
        d2d,
        st,
        tab1,
        "Paste Path (.exe / .lnk / Folder)",
        if st.home_app_modal_tab == 1 { BtnStyle::Accent } else { BtnStyle::Neutral },
        HitAction::HomeSwitchAppModalTab(1),
    );

    if st.home_app_modal_tab == 0 {
        let search_r = Rect::new(mx + 18.0, tab_y + 36.0, mw - 36.0, 26.0);
        draw_input(
            d2d,
            st,
            search_r,
            &st.app_search_in.clone(),
            "Search installed apps…",
            st.focus == TextFocus::AppSearch,
            HitAction::FocusInput(TextFocus::AppSearch),
        );

        let q = st.app_search_in.trim().to_ascii_lowercase();
        let filtered: Vec<(usize, String, String)> = st
            .scanned_apps
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.id.ends_with(':') && (q.is_empty() || a.name.to_ascii_lowercase().contains(&q)))
            .map(|(i, a)| (i, a.name.clone(), a.id.clone()))
            .collect();

        let list_y = search_r.y + 34.0;
        let max_rows = ((my + mh - 46.0 - list_y) / 30.0).floor().max(1.0) as usize;
        if st.apps_modal_scroll + max_rows > filtered.len() {
            st.apps_modal_scroll = filtered.len().saturating_sub(max_rows);
        }
        if filtered.is_empty() {
            let empty_msg = if st.apps_scanning {
                "Loading installed & Store apps…"
            } else {
                "No matching apps found."
            };
            d2d.draw_text(empty_msg, mx + 18.0, list_y + 18.0, mw - 36.0, 28.0, 11.5, t.text_dim, false, TextAlign::Center, true);
        } else {
            for (row_i, (orig_idx, name, path)) in filtered.iter().skip(st.apps_modal_scroll).take(max_rows).enumerate() {
                let rr = Rect::new(mx + 18.0, list_y + row_i as f32 * 30.0, mw - 36.0, 28.0);
                let hov = st.is_hovered(rr);
                d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, if hov { t.ctrl_hover } else { t.surface_bg });
                draw_app_icon(d2d, st, path, false, rr.x + 15.0, rr.y + 14.0, 16.0);
                d2d.draw_text(name, rr.x + 30.0, rr.y, rr.w - 86.0, rr.h, 11.8, t.text_bright, false, TextAlign::Left, true);
                let pinned = st.settings.home.pinned_apps.iter().any(|p| p.path.eq_ignore_ascii_case(path));
                if pinned {
                    d2d.draw_text("Added", rr.x + rr.w - 52.0, rr.y, 44.0, rr.h, 10.5, t.text_dim, false, TextAlign::Right, true);
                } else {
                    d2d.draw_text("+ Add", rr.x + rr.w - 52.0, rr.y, 44.0, rr.h, 10.8, Rgba::rgb(56, 189, 248), true, TextAlign::Right, true);
                    st.push_hit(rr, HitAction::HomeAddScannedApp(*orig_idx));
                }
            }
        }
        draw_button(d2d, st, Rect::new(mx + mw - 86.0, my + mh - 36.0, 68.0, 24.0), "Close", BtnStyle::Neutral, HitAction::HomeCloseModal);
    } else {
        let py = tab_y + 42.0;
        d2d.draw_text("Path (.exe, .lnk, folder, or shell:AppsFolder\\...)", mx + 18.0, py, mw - 36.0, 16.0, 11.0, t.text_dim, false, TextAlign::Left, true);
        draw_input(
            d2d,
            st,
            Rect::new(mx + 18.0, py + 20.0, mw - 36.0, 28.0),
            &st.app_path_in.clone(),
            r#"e.g. C:\Users\you\Downloads  (Ctrl+V to paste)"#,
            st.focus == TextFocus::AppPath,
            HitAction::FocusInput(TextFocus::AppPath),
        );
        d2d.draw_text("Custom label (optional)", mx + 18.0, py + 62.0, mw - 36.0, 16.0, 11.0, t.text_dim, false, TextAlign::Left, true);
        draw_input(
            d2d,
            st,
            Rect::new(mx + 18.0, py + 82.0, mw - 36.0, 28.0),
            &st.app_label_in.clone(),
            "Leave empty to auto-name from file/folder",
            st.focus == TextFocus::AppLabel,
            HitAction::FocusInput(TextFocus::AppLabel),
        );
        d2d.draw_wrapped_text(
            "Tip: In File Explorer, press Ctrl+Shift+C on any app or folder and paste it above. Scripts (.bat, .cmd, .ps1) are blocked for safety.",
            mx + 18.0,
            py + 124.0,
            mw - 36.0,
            40.0,
            11.0,
            t.text_dim,
            false,
            TextAlign::Left,
        );
        draw_button(d2d, st, Rect::new(mx + mw - 166.0, my + mh - 36.0, 68.0, 24.0), "Cancel", BtnStyle::Neutral, HitAction::HomeCloseModal);
        draw_button(d2d, st, Rect::new(mx + mw - 90.0, my + mh - 36.0, 72.0, 24.0), "Add", BtnStyle::Accent, HitAction::HomeSaveAppPath);
    }
}
