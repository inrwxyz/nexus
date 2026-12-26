// cs/trigger_pill_render.rs — Rounded Direct2D anodized metal renderer with true-color icons.

use std::collections::HashMap;
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use super::{ease_out_cubic, HitZone, ToolbarConfig, ToolbarHit};
use crate::modules::home_tools;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::theme::{Rgba, Theme};

fn dock_radii(edge: &str) -> (f32, f32, f32, f32) {
    let r = 18.0;
    match edge {
        "left" => (0.0, r, r, 0.0),
        "top" => (0.0, 0.0, r, r),
        _ => (r, 0.0, 0.0, r), // right-docked: smooth rounded left top & bottom corners, flush right edge
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_toolbar(
    d2d: &mut D2d,
    favicons: &HashMap<String, ID2D1Bitmap>,
    ui_icons: &HashMap<String, ID2D1Bitmap>,
    apps_open: bool,
    cfg: &ToolbarConfig,
    links: &[(String, String)],
    hits: &[HitZone],
    hover_hit: Option<&ToolbarHit>,
    as_pill: bool,
    lw: f32,
    lh: f32,
    scale: f32,
    ram_pct: u32,
    boost_start: Option<Instant>,
    boost_from: u32,
    boost_to: u32,
    up_bps: f64,
    dn_bps: f64,
    boost_anim_secs: f32,
) {
    let t = if cfg.is_light { Theme::light() } else { Theme::dark() };
    d2d.set_scale(scale);
    if as_pill {
        // Bare solid rounded-cap edge handle (white in Dark, dark ink in Light) — zero outer capsule.
        d2d.begin_transparent();
        let pr = (lw.min(lh) * 0.5).max(1.5);
        d2d.fill_rounded(0.0, 0.0, lw, lh, pr, t.accent);
        let _ = d2d.end();
        return;
    }

    d2d.begin_transparent();
    let radii = dock_radii(&cfg.edge);
    d2d.draw_metal_shell_rounded(0.0, 0.0, lw, lh, radii, &t, t.outer_border, Some(cfg.edge.as_str()));

    let is_top = cfg.edge == "top";
    let fg = t.text_bright;
    let dim = t.text_dim;
    let blue = if cfg.is_light { Rgba::rgb(2, 132, 199) } else { Rgba::rgb(56, 189, 248) };

    for h in hits {
        let is_active_apps = apps_open && h.kind == ToolbarHit::AppsLauncher;
        if is_active_apps {
            d2d.fill_rounded(h.x, h.y, h.w, h.h, 5.0, blue.with_alpha(0.22));
            d2d.stroke_rounded(h.x, h.y, h.w, h.h, 5.0, blue.with_alpha(0.55), 1.0);
        } else if hover_hit == Some(&h.kind) && h.kind != ToolbarHit::Orb {
            d2d.fill_rounded(h.x, h.y, h.w, h.h, 5.0, t.ctrl_hover);
        }
    }

    // 1. Crisp 40px RAM % Ring Orb with sky-blue gradient + boost pulse animation
    if let Some(orb) = hits.first() {
        let ocx = orb.x + orb.w * 0.5;
        let ocy = orb.y + orb.h * 0.5;
        let orad = 16.0;

        let (disp_pct, spin_rad, ring_sw, pulse_ring) = if let Some(t0) = boost_start {
            let prog = (t0.elapsed().as_secs_f32() / boost_anim_secs).clamp(0.0, 1.0);
            let ease = ease_out_cubic(prog);
            let tgt = if boost_to > 0 { boost_to } else { ram_pct };
            let from = boost_from as f32;
            let p = if prog < 0.42 {
                from * (1.0 - (prog / 0.42) * 0.72)
            } else {
                let k = ease_out_cubic((prog - 0.42) / 0.58);
                from * 0.28 + (tgt as f32 - from * 0.28) * k
            };
            let sw = 3.0 + (prog * std::f32::consts::PI).sin() * 1.3;
            let pr = (prog * std::f32::consts::PI).sin();
            (p.round().clamp(0.0, 100.0) as u32, ease * std::f32::consts::TAU * 2.0, sw, pr)
        } else {
            (ram_pct.min(100), 0.0, 3.0, 0.0)
        };

        if pulse_ring > 0.02 {
            d2d.fill_circle(ocx, ocy, orad + 2.0, blue.with_alpha(pulse_ring * 0.20));
        } else {
            d2d.fill_circle(ocx, ocy, orad - 1.2, blue.with_alpha(0.08));
        }
        d2d.stroke_circle(ocx, ocy, orad, t.ring_track, ring_sw);
        let pct = disp_pct.min(100);
        if pct > 0 {
            let segs = ((pct as f32 / 100.0) * 28.0).ceil().max(1.0) as usize;
            let total_swp = (pct as f32 / 100.0) * std::f32::consts::TAU;
            let step = total_swp / segs as f32;
            let base_a = -std::f32::consts::FRAC_PI_2 + spin_rad;
            for idx in 0..segs {
                let f = idx as f32 / segs.max(1) as f32;
                let col = t.ring_s1.blend(t.ring_s2, f);
                let a0 = base_a + idx as f32 * step;
                let a1 = a0 + step + 0.03;
                d2d.stroke_arc(
                    (ocx + a0.cos() * orad, ocy + a0.sin() * orad),
                    (ocx + a1.cos() * orad, ocy + a1.sin() * orad),
                    orad,
                    orad,
                    false,
                    true,
                    col,
                    ring_sw,
                );
            }
        }
        d2d.draw_text(&format!("{pct}%"), orb.x, orb.y, orb.w, orb.h, 11.0, fg, true, TextAlign::Center, true);
    }

    // 2. Clean 2-line readable network speed
    let (up_v, up_u) = home_tools::format_speed_pair(up_bps, "↑");
    let (dn_v, dn_u) = home_tools::format_speed_pair(dn_bps, "↓");
    if is_top {
        d2d.draw_text(&up_v, 52.0, 10.0, 40.0, 15.0, 10.5, fg, true, TextAlign::Center, true);
        d2d.draw_text(&up_u, 52.0, 25.0, 40.0, 13.0, 8.2, dim, false, TextAlign::Center, true);
        d2d.draw_text(&dn_v, 94.0, 10.0, 40.0, 15.0, 10.5, fg, true, TextAlign::Center, true);
        d2d.draw_text(&dn_u, 94.0, 25.0, 40.0, 13.0, 8.2, dim, false, TextAlign::Center, true);
        d2d.draw_line(139.0, 11.0, 139.0, lh - 11.0, t.divider, 1.0);
    } else {
        d2d.draw_text(&up_v, 2.0, 56.0, lw - 4.0, 14.0, 10.4, fg, true, TextAlign::Center, true);
        d2d.draw_text(&up_u, 2.0, 70.0, lw - 4.0, 12.0, 8.0, dim, false, TextAlign::Center, true);
        d2d.draw_text(&dn_v, 2.0, 86.0, lw - 4.0, 14.0, 10.4, fg, true, TextAlign::Center, true);
        d2d.draw_text(&dn_u, 2.0, 100.0, lw - 4.0, 12.0, 8.0, dim, false, TextAlign::Center, true);
        d2d.draw_line(10.0, 119.0, lw - 10.0, 119.0, t.divider, 1.0);
    }

    // 3. True-color icons: Circle to Search, Music Search, [Apps launcher], divider, shortcuts, favicons, Smart Search, Menu
    let mut sep_shortcuts_drawn = false;
    let mut sep_links_drawn = false;
    let mut sep_search_drawn = false;
    let draw_ico = |d: &D2d, id: &str, cx: f32, cy: f32, sz: f32| {
        if let Some(bmp) = ui_icons.get(id) {
            d.draw_bitmap(bmp, (cx - sz * 0.5).round(), (cy - sz * 0.5).round(), sz, sz);
        }
    };
    for h in hits {
        let cx = (h.x + h.w * 0.5).round();
        let cy = (h.y + h.h * 0.5).round();
        match &h.kind {
            ToolbarHit::MusicSearch => draw_ico(d2d, "music", cx, cy, 19.0),
            ToolbarHit::AppsLauncher => draw_ico(d2d, "apps", cx, cy, 19.0),
            ToolbarHit::Shortcut(id) => {
                if id != "cts" && !sep_shortcuts_drawn {
                    sep_shortcuts_drawn = true;
                    if is_top {
                        d2d.draw_line(h.x - 4.5, 11.0, h.x - 4.5, lh - 11.0, t.divider, 1.0);
                    } else {
                        d2d.draw_line(10.0, h.y - 4.5, lw - 10.0, h.y - 4.5, t.divider, 1.0);
                    }
                }
                draw_ico(d2d, id, cx, cy, 19.0);
            }
            ToolbarHit::QuickLink(i) => {
                if !sep_links_drawn {
                    sep_links_drawn = true;
                    if is_top {
                        d2d.draw_line(h.x - 5.0, 11.0, h.x - 5.0, lh - 11.0, t.divider, 1.0);
                    } else {
                        d2d.draw_line(10.0, h.y - 5.5, lw - 10.0, h.y - 5.5, t.divider, 1.0);
                    }
                }
                if let Some((lbl, url)) = links.get(*i) {
                    let dom = home_tools::extract_domain(url);
                    if let Some(bmp) = favicons.get(&dom) {
                        d2d.draw_bitmap(bmp, (cx - 9.0).round(), (cy - 9.0).round(), 18.0, 18.0);
                    } else {
                        let ch = lbl
                            .chars()
                            .next()
                            .or_else(|| dom.chars().next())
                            .unwrap_or('?')
                            .to_ascii_uppercase()
                            .to_string();
                        d2d.fill_rounded(cx - 9.0, cy - 9.0, 18.0, 18.0, 3.0, t.ctrl_bg);
                        d2d.draw_text(&ch, cx - 9.0, cy - 9.0, 18.0, 18.0, 10.2, fg, true, TextAlign::Center, true);
                    }
                }
            }
            ToolbarHit::SmartSearch => {
                if !sep_search_drawn {
                    sep_search_drawn = true;
                    if is_top {
                        d2d.draw_line(h.x - 5.0, 11.0, h.x - 5.0, lh - 11.0, t.divider, 1.0);
                    } else {
                        d2d.draw_line(10.0, h.y - 5.5, lw - 10.0, h.y - 5.5, t.divider, 1.0);
                    }
                }
                draw_ico(d2d, "search", cx, cy, 19.0);
            }
            ToolbarHit::Menu => {
                for d in [-5.0, 0.0, 5.0] {
                    d2d.fill_circle(cx + d, cy, 1.5, dim);
                }
            }
            _ => {}
        }
    }

    let _ = d2d.end();
}
