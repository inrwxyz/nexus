//! Phone Link, Remote Terminal security modal, and Screen Mirror page renderers.

use super::widgets::{
    draw_button, draw_input, draw_row_shell, draw_section_label, draw_segmented_str,
    draw_segmented_u16, draw_segmented_u32, draw_switch_row, BtnStyle,
};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{HitAction, Rect, TextFocus, UiState};
use crate::ui::theme::Rgba;

pub(super) fn draw_companion(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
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
        let panel = Rect::new(x - 10.0, y, w + 20.0, 246.0);
        d2d.fill_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.surface_bg);
        d2d.stroke_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.card_border, 1.0);
        d2d.draw_qr(sz, &bits, panel.x + 14.0, panel.y + 12.0, 222.0);
        d2d.draw_text("Scan with Inex Link Companion", panel.x + 252.0, panel.y + 92.0, panel.w - 272.0, 24.0, 13.5, t.accent, true, TextAlign::Left, true);
        d2d.draw_wrapped_text("Keep PC and phone on the same local Wi-Fi network.", panel.x + 252.0, panel.y + 120.0, panel.w - 272.0, 40.0, 12.0, t.text_muted, false, TextAlign::Left);
        y += 258.0;
    } else if st.settings.companion.auth_token.is_some() {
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

        let dev_name = st.settings.companion.paired_device.clone().unwrap_or_else(|| "Paired Phone".to_string());
        d2d.draw_text(&dev_name, px + 50.0, panel.y, panel.w - 180.0, panel.h, 13.5, t.text_bright, true, TextAlign::Left, true);
        draw_button(d2d, st, Rect::new(panel.x + panel.w - 88.0, panel.y + 30.5, 72.0, 25.0), "Unpair", BtnStyle::Danger, HitAction::UnpairCompanion);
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

pub(super) fn draw_scrcpy(d2d: &mut D2d, st: &mut UiState, x: f32, mut y: f32, w: f32) -> f32 {
    let t = st.theme.clone();
    let on = st.settings.module_enabled("scrcpy");
    let status_sub = mirror_status_subtitle(st.mirror_running, st.mirror_checking, &st.mirror_devices, &st.mirror_status);
    y = draw_switch_row(d2d, st, x, y, w, "Enable Screen Mirror", Some(&status_sub), on, true, HitAction::ToggleModule("scrcpy"));

    if let Some((sz, bits)) = st.mirror_qr.clone() {
        y += 8.0;
        let panel = Rect::new(x - 10.0, y, w + 20.0, 246.0);
        d2d.fill_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.surface_bg);
        d2d.stroke_rounded(panel.x, panel.y, panel.w, panel.h, 2.0, t.card_border, 1.0);
        d2d.draw_qr(sz, &bits, panel.x + 14.0, panel.y + 12.0, 222.0);
        d2d.draw_text("Wireless Debugging QR", panel.x + 252.0, panel.y + 78.0, panel.w - 344.0, 24.0, 13.5, t.accent, true, TextAlign::Left, true);
        let msg = if st.mirror_qr_msg.is_empty() { "Scan in Wireless debugging → Pair device with QR code" } else { &st.mirror_qr_msg };
        let msg_col = if st.mirror_qr_state == "error" { t.danger } else { t.text_muted };
        d2d.draw_wrapped_text(msg, panel.x + 252.0, panel.y + 98.0, panel.w - 344.0, 56.0, 12.0, msg_col, false, TextAlign::Left);
        d2d.draw_text("Camera not scanning? Use Pair code ▾ below.", panel.x + 252.0, panel.y + 158.0, panel.w - 344.0, 18.0, 10.6, t.text_dim, false, TextAlign::Left, true);
        draw_button(d2d, st, Rect::new(panel.x + panel.w - 78.0, panel.y + 110.0, 64.0, 26.0), "Cancel", BtnStyle::Neutral, HitAction::MirrorQrToggle);
        y += 256.0;
    }

    y += 10.0;
    y = draw_section_label(d2d, &t, x, y, "Connection");

    // 1. Single compact Device + Transport row (merges old ADB Status, device row & USB cable row).
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    if let Some(d) = st.mirror_devices.first().cloned() {
        let ready = d.state == "device";
        let name = if d.model.is_empty() { d.serial.clone() } else { d.model.clone() };
        let transport = if !d.is_wireless && ready {
            "USB cable"
        } else if !d.is_wireless {
            "USB — authorize on phone"
        } else if ready {
            "Wi-Fi"
        } else {
            d.state.as_str()
        };
        let t_col = if !d.is_wireless && ready { t.ok } else if ready { t.text_muted } else { t.danger };
        let right_reserve = if !d.is_wireless { 172.0 } else { 82.0 };
        let nw = d2d.measure_text_w(&name, 12.5, true);
        d2d.draw_text(&name, x, row_y, nw + 6.0, 40.0, 12.5, t.accent, true, TextAlign::Left, true);
        let detail = format!("·  {transport}  ·  {}", d.serial);
        d2d.draw_mono(&detail, x + nw + 10.0, row_y, (w - right_reserve - nw - 12.0).max(60.0), 40.0, 10.8, t_col, TextAlign::Left, true);
        if !d.is_wireless {
            draw_button(d2d, st, Rect::new(x + w - 164.0, row_y + 7.5, 86.0, 25.0), "Make Wi-Fi", BtnStyle::Neutral, HitAction::MirrorMakePermanent(d.serial.clone()));
        }
        draw_button(d2d, st, Rect::new(x + w - 70.0, row_y + 7.5, 70.0, 25.0), "Remove", BtnStyle::Danger, HitAction::MirrorRemoveDevice(d.serial));
    } else {
        let status_txt = if st.mirror_checking {
            "Checking USB & Wi-Fi devices…"
        } else {
            "No device connected"
        };
        d2d.draw_text(status_txt, x, row_y, w - 160.0, 40.0, 12.2, t.text_dim, false, TextAlign::Left, true);
        let (usb_msg, usb_ok) = usb_cable_status(&st.mirror_devices, st.mirror_checking);
        d2d.draw_text(usb_msg, x + w - 160.0, row_y, 160.0, 40.0, 11.2, if usb_ok { t.ok } else { t.text_dim }, false, TextAlign::Right, true);
    }

    // 2. Single compact action row — Pair code & IP & port stay collapsed until clicked!
    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 38.0, false);
    d2d.draw_text("Connect & pair", x, row_y, 160.0, 38.0, 12.2, t.text_bright, false, TextAlign::Left, true);
    let ip_btn_r = Rect::new(x + w - 92.0, row_y + 6.5, 92.0, 25.0);
    let pair_tog_r = Rect::new(ip_btn_r.x - 98.0, row_y + 6.5, 92.0, 25.0);
    let qr_btn_r = Rect::new(pair_tog_r.x - 84.0, row_y + 6.5, 78.0, 25.0);
    draw_button(
        d2d,
        st,
        qr_btn_r,
        if st.mirror_qr.is_some() { "Hide QR" } else { "Show QR" },
        if st.mirror_qr.is_some() { BtnStyle::Accent } else { BtnStyle::Neutral },
        HitAction::MirrorQrToggle,
    );
    draw_button(
        d2d,
        st,
        pair_tog_r,
        if st.mirror_show_pair_code { "Pair code ▴" } else { "Pair code ▾" },
        if st.mirror_show_pair_code { BtnStyle::Accent } else { BtnStyle::Neutral },
        HitAction::MirrorTogglePairCode,
    );
    draw_button(
        d2d,
        st,
        ip_btn_r,
        if st.mirror_show_ip_connect { "IP & port ▴" } else { "IP & port ▾" },
        if st.mirror_show_ip_connect { BtnStyle::Accent } else { BtnStyle::Neutral },
        HitAction::MirrorToggleIpConnect,
    );

    if st.mirror_show_pair_code {
        let row_y = y;
        y = draw_row_shell(d2d, st, x, y, w, 38.0, false);
        d2d.draw_text("Pair with code", x, row_y, 130.0, 38.0, 12.0, t.text_muted, false, TextAlign::Left, true);
        let pair_btn_r = Rect::new(x + w - 70.0, row_y + 6.5, 70.0, 25.0);
        let pcode_r = Rect::new(pair_btn_r.x - 68.0, row_y + 6.5, 62.0, 25.0);
        let pport_r = Rect::new(pcode_r.x - 60.0, row_y + 6.5, 54.0, 25.0);
        let pip_r = Rect::new(pport_r.x - 122.0, row_y + 6.5, 116.0, 25.0);
        draw_input(d2d, st, pip_r, &st.mirror_pair_ip.clone(), "Phone IP", st.focus == TextFocus::PairIp, HitAction::FocusInput(TextFocus::PairIp));
        draw_input(d2d, st, pport_r, &st.mirror_pair_port.clone(), "Port", st.focus == TextFocus::PairPort, HitAction::FocusInput(TextFocus::PairPort));
        draw_input(d2d, st, pcode_r, &st.mirror_pair_code.clone(), "6-digit", st.focus == TextFocus::PairCode, HitAction::FocusInput(TextFocus::PairCode));
        draw_button(d2d, st, pair_btn_r, if st.mirror_pairing { "…" } else { "Pair" }, BtnStyle::Accent, HitAction::MirrorPairCode);
    }

    if st.mirror_show_ip_connect {
        let row_y = y;
        y = draw_row_shell(d2d, st, x, y, w, 38.0, false);
        d2d.draw_text("IP & port", x, row_y, 160.0, 38.0, 12.0, t.text_muted, false, TextAlign::Left, true);
        let conn_r = Rect::new(x + w - 70.0, row_y + 6.5, 70.0, 25.0);
        let port_r = Rect::new(conn_r.x - 60.0, row_y + 6.5, 54.0, 25.0);
        let ip_r = Rect::new(port_r.x - 122.0, row_y + 6.5, 116.0, 25.0);
        draw_input(d2d, st, ip_r, &st.mirror_ip.clone(), "Phone IP", st.focus == TextFocus::MirrorIp, HitAction::FocusInput(TextFocus::MirrorIp));
        draw_input(d2d, st, port_r, &st.mirror_port.clone(), "5555", st.focus == TextFocus::MirrorPort, HitAction::FocusInput(TextFocus::MirrorPort));
        draw_button(d2d, st, conn_r, "Connect", BtnStyle::Accent, HitAction::MirrorConnectIp);
    }

    y += 8.0;
    y = draw_section_label(d2d, &t, x, y, "Stream");
    let p = st.mirror_prefs.clone();

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 36.0, false);
    d2d.draw_text("Resolution", x, row_y, 200.0, 36.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u16(d2d, st, Rect::new(x + w - 196.0, row_y + 6.0, 196.0, 24.0), &[(1280, "720p"), (1920, "1080p"), (0, "Original")], p.max_size, HitAction::MirrorSetRes);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 36.0, false);
    d2d.draw_text("Bitrate", x, row_y, 200.0, 36.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u32(d2d, st, Rect::new(x + w - 152.0, row_y + 6.0, 152.0, 24.0), &[(4, "4M"), (8, "8M"), (16, "16M")], p.bitrate_mbps, HitAction::MirrorSetBitrate);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 36.0, false);
    d2d.draw_text("Frame rate", x, row_y, 200.0, 36.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u16(d2d, st, Rect::new(x + w - 116.0, row_y + 6.0, 116.0, 24.0), &[(60, "60"), (120, "120")], p.max_fps, HitAction::MirrorSetFps);

    y = draw_switch_row(d2d, st, x, y, w, "Turn phone screen off", None, p.turn_screen_off, false, HitAction::MirrorToggleScreenOff);
    y = draw_switch_row(d2d, st, x, y, w, "Phone audio", None, p.audio_enabled, false, HitAction::MirrorToggleAudio);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Audio buffer", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_u16(d2d, st, Rect::new(x + w - 194.0, row_y + 8.0, 194.0, 24.0), &[(40, "40 ms"), (120, "120 ms"), (250, "250 ms")], p.audio_buffer_ms, HitAction::MirrorSetAudioBuf);

    let row_y = y;
    y = draw_row_shell(d2d, st, x, y, w, 40.0, false);
    d2d.draw_text("Audio codec", x, row_y, 200.0, 40.0, 12.5, t.text_bright, false, TextAlign::Left, true);
    draw_segmented_str(d2d, st, Rect::new(x + w - 164.0, row_y + 8.0, 164.0, 24.0), &[("auto", "Auto"), ("opus", "Opus"), ("aac", "AAC")], &p.audio_codec, HitAction::MirrorSetAudioCodec);

    y = draw_switch_row(d2d, st, x, y, w, "Also play on phone", None, p.audio_dup, false, HitAction::MirrorToggleAudioDup);
    y
}

pub(super) fn draw_terminal_modal(d2d: &mut D2d, st: &mut UiState, win_w: f32, win_h: f32) {
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, win_w, win_h, Rgba::rgba(0, 0, 0, 175));
    let mw = 460.0_f32.min(win_w - 40.0);
    let mh = 228.0;
    let mx = (win_w - mw) * 0.5;
    let my = (win_h - mh) * 0.5;
    d2d.fill_rounded(mx, my, mw, mh, 2.0, t.modal_bg);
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

fn mirror_status_subtitle(running: bool, checking: bool, devices: &[nexus_mirror_engine::DeviceInfo], status: &str) -> String {
    let low = status.to_lowercase();
    let is_err = low.contains("failed")
        || low.contains("error")
        || low.contains("timed out")
        || low.contains("exited")
        || low.contains("not found");
    if running {
        "Mirroring active".to_string()
    } else if status == "Starting mirror…" {
        "Starting mirror…".to_string()
    } else if checking {
        "Checking USB and Wi-Fi ADB devices…".to_string()
    } else if is_err {
        status.to_string()
    } else if let Some(d) = devices.first() {
        if d.model.is_empty() { d.serial.clone() } else { d.model.clone() }
    } else {
        status.to_string()
    }
}

fn usb_cable_status(devices: &[nexus_mirror_engine::DeviceInfo], checking: bool) -> (&'static str, bool) {
    if devices.iter().any(|d| !d.is_wireless && d.state == "device") {
        ("Connected via USB cable", true)
    } else if devices.iter().any(|d| d.is_wireless && d.state == "device") {
        ("Connected wirelessly", false)
    } else if devices.iter().any(|d| !d.is_wireless) {
        ("USB detected — authorize on phone", false)
    } else if checking {
        ("Checking…", false)
    } else {
        ("Not connected", false)
    }
}

#[cfg(test)]
mod tests {
    use super::{mirror_status_subtitle, usb_cable_status};
    use nexus_mirror_engine::DeviceInfo;

    fn dev(serial: &str, state: &str, is_wireless: bool) -> DeviceInfo {
        DeviceInfo { serial: serial.to_string(), state: state.to_string(), model: "Phone".to_string(), is_wireless }
    }

    #[test]
    fn usb_cable_status_reports_transport_accurately() {
        assert_eq!(usb_cable_status(&[], false), ("Not connected", false));
        assert_eq!(usb_cable_status(&[], true), ("Checking…", false));
        assert_eq!(usb_cable_status(&[dev("192.168.1.10:5555", "device", true)], false), ("Connected wirelessly", false));
        assert_eq!(usb_cable_status(&[dev("RE608EL1", "unauthorized", false)], false), ("USB detected — authorize on phone", false));
        assert_eq!(
            usb_cable_status(&[dev("192.168.1.10:5555", "device", true), dev("RE608EL1", "device", false)], false),
            ("Connected via USB cable", true)
        );
    }

    #[test]
    fn mirror_status_subtitle_surfaces_errors_even_when_connected() {
        let devs = [dev("RE608EL1", "device", false)];
        assert_eq!(mirror_status_subtitle(false, false, &devs, "Screen Mirror failed: socket closed"), "Screen Mirror failed: socket closed");
        assert_eq!(mirror_status_subtitle(false, false, &devs, "Not running"), "Phone");
        assert_eq!(mirror_status_subtitle(true, false, &devs, "Screen Mirror failed: stale"), "Mirroring active");
    }
}
