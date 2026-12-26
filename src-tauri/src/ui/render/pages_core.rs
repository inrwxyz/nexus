//! Voice, Commands, Circle to Search, System, and About page renderers.

use super::widgets::{
    draw_button, draw_row_shell, draw_section_label, draw_segmented_str, draw_switch_row, BtnStyle,
};
use crate::ui::commands_data::{lang_label, COMMAND_GROUPS};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{HitAction, Rect, UiState};
use crate::ui::theme::Rgba;

pub(super) fn draw_voice(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let voice_on = st.settings.module_enabled("voice");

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
    draw_segmented_str(d2d, st, Rect::new(x + w - 236.0, y - 32.0, 236.0, 24.0), &wake_opts, &wake, HitAction::SetWakeWord);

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

pub(super) fn draw_commands(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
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
        d2d.draw_text("No matching commands", x, y + 32.0, w, 26.0, 12.5, t.text_dim, false, TextAlign::Center, true);
        y += 80.0;
    }
    y
}

pub(super) fn draw_search(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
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
    let hk_txt = if st.recording_hotkey { "Press key…".to_string() } else { st.settings.circle_search.hotkey.clone() };
    d2d.draw_mono(&hk_txt, btn_r.x - 140.0, row_y, 130.0, row_h, 11.5, if st.recording_hotkey { t.accent } else { t.ok }, TextAlign::Right, true);
    draw_button(d2d, st, btn_r, if st.recording_hotkey { "Cancel" } else { "Record" }, if st.recording_hotkey { BtnStyle::Accent } else { BtnStyle::Neutral }, HitAction::StartHotkeyRecord);

    let act = st.settings.circle_search.default_action.clone();
    let act_opts = [("ask", "Ask"), ("ocr", "OCR"), ("translate", "Translate"), ("lens", "Lens")];
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Default Action", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_str(d2d, st, Rect::new(x + w - 254.0, row_y + 8.0, 254.0, 24.0), &act_opts, &act, HitAction::SetCsAction);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Target Language", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_button(d2d, st, Rect::new(x + w - 110.0, row_y + 7.5, 110.0, 25.0), &format!("{} ▾", lang_label(&st.settings.circle_search.target_lang)), BtnStyle::Neutral, HitAction::CycleCsLang);

    let tm = st.settings.circle_search.translate_mode.clone();
    let tm_opts = [("in_place", "In-Place"), ("google_web", "Google Web")];
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Translation Mode", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_str(d2d, st, Rect::new(x + w - 176.0, row_y + 8.0, 176.0, 24.0), &tm_opts, &tm, HitAction::SetCsTranslateMode);

    // Independent Search Browser (separate from Quick Links browser on Home)
    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Web & Smart Search");
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Search Browser", x, row_y, 220.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    let sbr_lbl = format!("{} ▾", crate::modules::smart_search::browser_label(&st.settings.home.search_browser));
    let sbr_w = (d2d.measure_text_w(&sbr_lbl, 11.5, false) + 22.0).max(96.0);
    draw_button(d2d, st, Rect::new(x + w - sbr_w, row_y + 7.5, sbr_w, 25.0), &sbr_lbl, BtnStyle::Neutral, HitAction::SearchCycleBrowser);
    y
}

pub(super) fn draw_system(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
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
        Rect::new(x + w - 204.0, row_y + 9.0, 204.0, 24.0),
        &[("dark", "Dark"), ("light", "Light"), ("system", "System")],
        &mode,
        HitAction::SetThemeMode,
    );

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Inex Island");
    let sys_isl = st.settings.island_animations;
    y = draw_switch_row(d2d, st, x, y, w, "Animation on Island", None, sys_isl, false, HitAction::ToggleSysIsland);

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

fn capsule_pts(cx: f32, cy: f32, hl: f32, r: f32) -> Vec<(f32, f32)> {
    let s = std::f32::consts::FRAC_1_SQRT_2;
    // Local +x goes up-right (s, -s); local +y goes down-right (s, s).
    let xf = |lx: f32, ly: f32| (cx + lx * s + ly * s, cy - lx * s + ly * s);
    let mut pts = Vec::with_capacity(26);
    for i in 0..=12 {
        let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / 12.0) * std::f32::consts::PI;
        pts.push(xf(hl + a.cos() * r, a.sin() * r));
    }
    for i in 0..=12 {
        let a = std::f32::consts::FRAC_PI_2 + (i as f32 / 12.0) * std::f32::consts::PI;
        pts.push(xf(-hl + a.cos() * r, a.sin() * r));
    }
    pts
}

fn draw_link_mark(d2d: &D2d, cx: f32, cy: f32, hi: Rgba, lo: Rgba, bg: Rgba) {
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let off = 4.4;
    let hl = 3.2;
    let r = 4.1;
    let c1 = (cx - off * s, cy + off * s);
    let c2 = (cx + off * s, cy - off * s);
    let p1 = capsule_pts(c1.0, c1.1, hl, r);
    let p2 = capsule_pts(c2.0, c2.1, hl, r);
    d2d.stroke_polygon(&p1, lo, 2.7);
    d2d.stroke_polygon(&p2, bg, 5.4);
    d2d.stroke_polygon(&p2, hi, 2.7);
    // Re-draw lower-right weave arc of c1 over c2 for crisp interlocking capsules.
    let xf = |lx: f32, ly: f32| (c1.0 + lx * s + ly * s, c1.1 - lx * s + ly * s);
    let mut weave = Vec::with_capacity(10);
    for i in 0..=8 {
        let a = (i as f32 / 8.0) * (std::f32::consts::FRAC_PI_2 * 0.95);
        weave.push(xf(hl + a.cos() * r, a.sin() * r));
    }
    d2d.stroke_polyline(&weave, bg, 5.4);
    d2d.stroke_polyline(&weave, lo, 2.7);
}

pub(super) fn draw_about(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let card = Rect::new(x - 10.0, y, w + 20.0, 62.0);
    d2d.fill_rounded(card.x, card.y, card.w, card.h, 2.0, t.surface_bg);
    d2d.stroke_rounded(card.x, card.y, card.w, card.h, 2.0, t.card_border, 1.0);
    draw_link_mark(d2d, card.x + 30.0, card.y + 31.0, t.accent, t.text_muted, t.surface_bg);
    let ver = concat!("v", env!("CARGO_PKG_VERSION"));
    d2d.draw_text("Inex Link", card.x + 56.0, card.y + 12.0, 74.0, 20.0, 13.5, t.accent, true, TextAlign::Left, true);
    d2d.draw_mono(ver, card.x + 128.0, card.y + 13.0, 64.0, 18.0, 11.5, t.text_dim, TextAlign::Left, true);
    d2d.draw_text("Voice automation, Circle to Search, Phone Link & Screen Mirror", card.x + 56.0, card.y + 32.0, card.w - 196.0, 18.0, 11.5, t.text_dim, false, TextAlign::Left, true);

    let has_installer = st.update_info.as_ref().and_then(|u| u.asset_url.as_ref()).is_some();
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
        ("Report a bug or suggest a feature", "GitHub Issues ↗", Some(HitAction::OpenUrl("https://github.com/inrwxyz/inex-link/issues")), t.text_dim),
        ("Releases & changelog", "GitHub Releases ↗", Some(HitAction::OpenUrl("https://github.com/inrwxyz/inex-link/releases")), t.text_dim),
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
