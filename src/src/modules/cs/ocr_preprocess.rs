//! Image preprocessing and surface color sampling for offline Windows.Media.Ocr.

/// Upscales captures and adds an edge-replicated quiet border so Windows.Media.Ocr detects tight crops
/// and small UI words sharply. Returns (scale_factor, pad_px, out_w, out_h, bgra_bytes).
pub(super) fn prepare_ocr_buffer(w: u32, h: u32, bgra: &[u8]) -> (u32, u32, u32, u32, Vec<u8>) {
    const MAX_OCR_DIM: u32 = 4400;
    let scale = if (w < 120 || h < 44) && w * 3 <= MAX_OCR_DIM && h * 3 <= MAX_OCR_DIM {
        3
    } else if w * 2 <= MAX_OCR_DIM && h * 2 <= MAX_OCR_DIM {
        2
    } else {
        1
    };

    let s_w = w.saturating_mul(scale);
    let s_h = h.saturating_mul(scale);
    let pad = if w > 0 && h > 0 && s_w + 16 <= MAX_OCR_DIM && s_h + 16 <= MAX_OCR_DIM {
        8
    } else {
        0
    };

    if scale == 1 && pad == 0 {
        return (1, 0, w, h, bgra.to_vec());
    }

    let nw = s_w + pad * 2;
    let nh = s_h + pad * 2;
    let s = scale as usize;
    let wu = w as usize;
    let nwu = nw as usize;
    let pad_u = pad as usize;
    let mut out = vec![0u8; nwu * (nh as usize) * 4];

    for y in 0..(h as usize) {
        let src_row = &bgra[y * wu * 4..(y + 1) * wu * 4];
        let mut scaled_row = vec![0u8; s_w as usize * 4];
        for (x, px) in src_row.as_chunks::<4>().0.iter().enumerate() {
            for dx in 0..s {
                let base = (x * s + dx) * 4;
                scaled_row[base..base + 4].copy_from_slice(px);
            }
        }
        let first_px = &src_row[0..4];
        let last_px = &src_row[(wu - 1) * 4..wu * 4];
        for dy in 0..s {
            let row_idx = pad_u + y * s + dy;
            let dst_row = &mut out[row_idx * nwu * 4..(row_idx + 1) * nwu * 4];
            for px_i in 0..pad_u {
                dst_row[px_i * 4..(px_i + 1) * 4].copy_from_slice(first_px);
            }
            dst_row[pad_u * 4..(pad_u + s_w as usize) * 4].copy_from_slice(&scaled_row);
            for px_i in (pad_u + s_w as usize)..nwu {
                dst_row[px_i * 4..(px_i + 1) * 4].copy_from_slice(last_px);
            }
        }
    }

    if pad_u > 0 && !bgra.is_empty() {
        let top_row = out[pad_u * nwu * 4..(pad_u + 1) * nwu * 4].to_vec();
        let bot_idx = pad_u + s_h as usize - 1;
        let bot_row = out[bot_idx * nwu * 4..(bot_idx + 1) * nwu * 4].to_vec();
        for r in 0..pad_u {
            out[r * nwu * 4..(r + 1) * nwu * 4].copy_from_slice(&top_row);
        }
        for r in (pad_u + s_h as usize)..(nh as usize) {
            out[r * nwu * 4..(r + 1) * nwu * 4].copy_from_slice(&bot_row);
        }
    }

    (scale, pad, nw, nh, out)
}

/// Sample perimeter pixels around a line's bounding rect to match background & readable contrast.
pub(super) fn sample_box_colors(
    w: u32,
    h: u32,
    bgra: &[u8],
    lx: f32,
    ly: f32,
    lw: f32,
    lh: f32,
) -> (String, String) {
    if w == 0 || h == 0 || bgra.len() < (w as usize * h as usize * 4) {
        return ("rgb(15, 19, 25)".to_string(), "#f8fafc".to_string());
    }

    let x0 = (lx.floor() as i32 - 4).clamp(0, w as i32 - 1);
    let y0 = (ly.floor() as i32 - 4).clamp(0, h as i32 - 1);
    let x1 = ((lx + lw).ceil() as i32 + 4).clamp(0, w as i32 - 1);
    let y1 = ((ly + lh).ceil() as i32 + 4).clamp(0, h as i32 - 1);

    let mut rs = Vec::with_capacity(20);
    let mut gs = Vec::with_capacity(20);
    let mut bs = Vec::with_capacity(20);

    let mut push_px = |px: i32, py: i32| {
        let idx = (py as usize * w as usize + px as usize) * 4;
        if idx + 3 < bgra.len() {
            bs.push(bgra[idx]);
            gs.push(bgra[idx + 1]);
            rs.push(bgra[idx + 2]);
        }
    };

    let steps = 8i32;
    let span_x = (x1 - x0).max(1);
    for i in 0..=steps {
        let sx = x0 + (span_x * i) / steps;
        push_px(sx, y0);
        push_px(sx, y1);
    }
    let mid_y = (y0 + y1) / 2;
    push_px(x0, mid_y);
    push_px(x1, mid_y);

    if rs.is_empty() {
        return ("rgb(15, 19, 25)".to_string(), "#f8fafc".to_string());
    }

    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    let mid = rs.len() / 2;
    let r = rs[mid];
    let g = gs[mid];
    let b = bs[mid];

    let luma = 0.2126 * (r as f32) + 0.7152 * (g as f32) + 0.0722 * (b as f32);
    if luma > 138.0 {
        (format!("rgb({r}, {g}, {b})"), "#0f172a".to_string())
    } else {
        (format!("rgb({r}, {g}, {b})"), "#f8fafc".to_string())
    }
}

fn sample_luma_stats(bgra: &[u8]) -> (usize, usize, usize, Vec<u32>, Vec<u32>) {
    let px_count = bgra.len() / 4;
    if px_count == 0 {
        return (0, 0, 0, Vec::new(), Vec::new());
    }
    let step = (px_count / 2500).max(1);
    let mut dark = 0usize;
    let mut bright = 0usize;
    let mut total = 0usize;
    let mut dark_lumas = Vec::new();
    let mut all_lumas = Vec::new();
    for px in bgra.as_chunks::<4>().0.iter().step_by(step) {
        let luma = (77u32 * px[2] as u32 + 150u32 * px[1] as u32 + 29u32 * px[0] as u32) >> 8;
        if luma < 115 {
            dark += 1;
            dark_lumas.push(luma);
        }
        if luma >= 215 {
            bright += 1;
        }
        all_lumas.push(luma);
        total += 1;
    }
    (dark, bright, total, dark_lumas, all_lumas)
}

/// Smoothly normalizes and inverts dark UI regions using the image's own dark surface baseline
/// and text ceiling (preserving ClearType antialiasing).
pub(super) fn build_smooth_dark_invert(bgra: &[u8]) -> Option<Vec<u8>> {
    let (dark, _, total, mut dark_lumas, all_lumas) = sample_luma_stats(bgra);
    if total == 0 || dark * 100 < total * 6 || dark_lumas.is_empty() {
        return None;
    }

    dark_lumas.sort_unstable();
    let dark_bg = dark_lumas[dark_lumas.len() * 35 / 100].min(85);
    let black_floor = (dark_bg + 8).min(96);

    let mut text_lumas: Vec<u32> = all_lumas
        .into_iter()
        .filter(|&l| l > black_floor + 12 && l <= 220)
        .collect();
    let white_ceil = if text_lumas.is_empty() {
        (black_floor + 110).min(195)
    } else {
        text_lumas.sort_unstable();
        text_lumas[text_lumas.len() * 88 / 100].clamp(black_floor + 55, 195)
    };
    let span = (white_ceil - black_floor).max(1);

    let mut out = vec![255u8; bgra.len()];
    for (src, dst) in bgra.as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<4>().0.iter_mut()) {
        let luma = (77u32 * src[2] as u32 + 150u32 * src[1] as u32 + 29u32 * src[0] as u32) >> 8;
        let v = if luma <= black_floor {
            255u8
        } else if luma >= white_ceil {
            0u8
        } else {
            (255 - ((luma - black_floor) * 255 / span)) as u8
        };
        dst[0] = v;
        dst[1] = v;
        dst[2] = v;
        dst[3] = 255;
    }
    Some(out)
}

/// Smoothly extracts bright white glyphs on colored/pastel surfaces (such as desktop icon labels).
pub(super) fn build_smooth_bright_mask(bgra: &[u8]) -> Option<Vec<u8>> {
    let (_, bright, total, _, _) = sample_luma_stats(bgra);
    if total == 0 || bright * 1000 < total || bright * 100 > total * 48 {
        return None;
    }

    let mut out = vec![255u8; bgra.len()];
    for (src, dst) in bgra.as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<4>().0.iter_mut()) {
        let luma = (77u32 * src[2] as u32 + 150u32 * src[1] as u32 + 29u32 * src[0] as u32) >> 8;
        let max_c = src[0].max(src[1]).max(src[2]);
        let min_c = src[0].min(src[1]).min(src[2]);
        let chroma = max_c - min_c;
        let v = if chroma > 54 || luma <= 178 {
            255u8
        } else if luma >= 232 {
            0u8
        } else {
            ((232 - luma) * 255 / 54) as u8
        };
        dst[0] = v;
        dst[1] = v;
        dst[2] = v;
        dst[3] = 255;
    }
    Some(out)
}
