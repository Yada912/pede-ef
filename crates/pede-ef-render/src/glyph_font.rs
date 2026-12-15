//! Pure-Rust TrueType (`.ttf`) vector font synthesizer from scanned OCR glyph bitmaps.
//!
//! Traces foreground character bitmaps into authentic closed TrueType contours (outer loops CW,
//! inner holes CCW in y-up font space so counters like `o`, `e`, `a`, `8` render accurately)
//! while preserving natural scanned stroke geometry, then packs a spec-compliant SFNT `.ttf`
//! loadable directly by PDFium (`load_true_type_from_bytes`) and OS font viewers.

use crate::{CachedFrame, RawOcrLine};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone)]
pub struct BinaryGlyph {
    pub width: usize,
    pub height: usize,
    /// Top-down row-major foreground mask (`true` = ink).
    pub mask: Vec<bool>,
    /// Ink bounding aspect weight / baseline offset ratio from bottom (0.0 = sits on baseline).
    pub descent_ratio: f64,
}

#[derive(Debug, Clone)]
pub struct SynthesizedFont {
    pub family_name: String,
    pub ttf_bytes: Vec<u8>,
    pub captured_chars: Vec<char>,
}

/// Segment recognized OCR word boxes on `frame` into per-character binary ink bitmaps.
pub fn extract_char_bitmaps_from_ocr(
    frame: &CachedFrame,
    raw_lines: &[RawOcrLine],
) -> BTreeMap<char, BinaryGlyph> {
    let fw = frame.width as i32;
    let fh = frame.height as i32;
    let mut best: BTreeMap<char, (f64, BinaryGlyph)> = BTreeMap::new();
    if fw <= 0 || fh <= 0 || frame.rgba.len() < (fw * fh * 4) as usize {
        return BTreeMap::new();
    }

    for line in raw_lines {
        for word in &line.words {
            let chars: Vec<char> = word.text.chars().filter(|c| !c.is_whitespace()).collect();
            if chars.is_empty() || word.w_px < 4.0 || word.h_px < 5.0 {
                continue;
            }
            let x0 = (word.x_px.floor() as i32 - 1).clamp(0, fw - 1);
            let y0 = (word.y_px.floor() as i32 - 1).clamp(0, fh - 1);
            let x1 = (word.x_px + word.w_px).ceil() as i32 + 1;
            let y1 = (word.y_px + word.h_px).ceil() as i32 + 1;
            let x1 = x1.clamp(x0 + 1, fw);
            let y1 = y1.clamp(y0 + 1, fh);
            let mut raw_w = (x1 - x0) as usize;
            let mut raw_h = (y1 - y0) as usize;
            if raw_w < 3 || raw_h < 4 || raw_w > 1200 || raw_h > 400 {
                continue;
            }

            // Sample raw luminance + 2x bilinear upscale on small crops for smoother vector contours
            let mut raw_lums = Vec::with_capacity(raw_w * raw_h);
            for ry in 0..raw_h {
                for rx in 0..raw_w {
                    let idx = (((y0 + ry as i32) * fw + (x0 + rx as i32)) * 4) as usize;
                    let l = 0.299 * frame.rgba[idx] as f64
                        + 0.587 * frame.rgba[idx + 1] as f64
                        + 0.114 * frame.rgba[idx + 2] as f64;
                    raw_lums.push(l);
                }
            }
            let (lums, w, h) = if raw_h < 34 {
                let uw = raw_w * 2;
                let uh = raw_h * 2;
                let mut up = Vec::with_capacity(uw * uh);
                for uy in 0..uh {
                    let fy = (uy as f64 + 0.5) / 2.0 - 0.5;
                    let y_a = fy.floor().clamp(0.0, (raw_h - 1) as f64) as usize;
                    let y_b = (y_a + 1).min(raw_h - 1);
                    let wy = (fy - y_a as f64).clamp(0.0, 1.0);
                    for ux in 0..uw {
                        let fx = (ux as f64 + 0.5) / 2.0 - 0.5;
                        let x_a = fx.floor().clamp(0.0, (raw_w - 1) as f64) as usize;
                        let x_b = (x_a + 1).min(raw_w - 1);
                        let wx = (fx - x_a as f64).clamp(0.0, 1.0);
                        let v00 = raw_lums[y_a * raw_w + x_a];
                        let v10 = raw_lums[y_a * raw_w + x_b];
                        let v01 = raw_lums[y_b * raw_w + x_a];
                        let v11 = raw_lums[y_b * raw_w + x_b];
                        let top = v00 * (1.0 - wx) + v10 * wx;
                        let bot = v01 * (1.0 - wx) + v11 * wx;
                        up.push(top * (1.0 - wy) + bot * wy);
                    }
                }
                (up, uw, uh)
            } else {
                (raw_lums, raw_w, raw_h)
            };

            let mut border_lums = Vec::with_capacity((w + h) * 2);
            for ry in 0..h {
                for rx in 0..w {
                    if ry == 0 || ry + 1 == h || rx == 0 || rx + 1 == w {
                        border_lums.push(lums[ry * w + rx]);
                    }
                }
            }
            border_lums.sort_by(|a, b| a.total_cmp(b));
            let bg_lum = border_lums
                .get((border_lums.len() * 3) / 4)
                .copied()
                .unwrap_or(245.0);
            let min_lum = lums.iter().copied().fold(255.0, f64::min);
            let max_lum = lums.iter().copied().fold(0.0, f64::max);
            let dark_on_light = (bg_lum - min_lum) >= (max_lum - bg_lum);
            let contrast = if dark_on_light {
                bg_lum - min_lum
            } else {
                max_lum - bg_lum
            };
            if contrast < 24.0 {
                continue;
            }
            let thresh = if dark_on_light {
                bg_lum - contrast * 0.44
            } else {
                bg_lum + contrast * 0.44
            };

            let raw_mask: Vec<bool> = lums
                .iter()
                .map(|&l| if dark_on_light { l < thresh } else { l > thresh })
                .collect();
            // Mild 3x3 despeckle: clear single-pixel scan noise without erasing thin serifs
            let mut mask = raw_mask.clone();
            if w > 3 && h > 3 {
                for ry in 1..h - 1 {
                    for rx in 1..w - 1 {
                        if !raw_mask[ry * w + rx] {
                            continue;
                        }
                        let mut nbrs = 0usize;
                        for dy in -1isize..=1 {
                            for dx in -1isize..=1 {
                                if dy == 0 && dx == 0 {
                                    continue;
                                }
                                let ny = (ry as isize + dy) as usize;
                                let nx = (rx as isize + dx) as usize;
                                if raw_mask[ny * w + nx] {
                                    nbrs += 1;
                                }
                            }
                        }
                        if nbrs == 0 {
                            mask[ry * w + rx] = false;
                        }
                    }
                }
            }
            let _ = (&mut raw_w, &mut raw_h);

            // Column ink projection for smart character splitting
            let mut col_ink = vec![0usize; w];
            for ry in 0..h {
                for rx in 0..w {
                    if mask[ry * w + rx] {
                        col_ink[rx] += 1;
                    }
                }
            }

            let weights: Vec<f64> = chars.iter().map(|&c| approx_char_weight(c)).collect();
            let total_w: f64 = weights.iter().sum::<f64>().max(1.0);
            let mut cuts = Vec::with_capacity(chars.len() + 1);
            cuts.push(0usize);
            let mut accum = 0.0;
            for &wt in weights.iter().take(chars.len().saturating_sub(1)) {
                accum += wt;
                let ideal = ((accum / total_w) * w as f64).round() as usize;
                let prev = *cuts.last().unwrap();
                let search_r = ((w as f64 / chars.len() as f64) * 0.28).round().max(1.0) as usize;
                let lo = ideal.saturating_sub(search_r).max(prev + 1);
                let hi = (ideal + search_r).min(w.saturating_sub(1));
                let mut best_x = ideal.clamp(lo, hi.max(lo));
                let mut best_score = usize::MAX;
                for x in lo..=hi {
                    let dist_pen = x.abs_diff(ideal) / 2;
                    let score = col_ink[x] * 4 + dist_pen;
                    if score < best_score {
                        best_score = score;
                        best_x = x;
                    }
                }
                cuts.push(best_x);
            }
            cuts.push(w);

            for (ci, &ch) in chars.iter().enumerate() {
                if !ch.is_ascii_graphic() {
                    continue;
                }
                let sx = cuts[ci];
                let ex = cuts[ci + 1];
                if ex <= sx + 1 {
                    continue;
                }
                let cw = ex - sx;
                let mut cmask = vec![false; cw * h];
                let mut ink_px = 0usize;
                let (mut min_rx, mut max_rx) = (cw, 0usize);
                let (mut min_ry, mut max_ry) = (h, 0usize);
                for ry in 0..h {
                    for rx in 0..cw {
                        let v = mask[ry * w + (sx + rx)];
                        cmask[ry * cw + rx] = v;
                        if v {
                            ink_px += 1;
                            min_rx = min_rx.min(rx);
                            max_rx = max_rx.max(rx);
                            min_ry = min_ry.min(ry);
                            max_ry = max_ry.max(ry);
                        }
                    }
                }
                if ink_px < 4 || max_rx < min_rx || max_ry < min_ry {
                    continue;
                }
                // Score prefers sharper, taller samples with reasonable aspect ratio
                let tw = (max_rx - min_rx + 1) as f64;
                let th = (max_ry - min_ry + 1) as f64;
                let fill_ratio = ink_px as f64 / (tw * th).max(1.0);
                let quality = (h as f64) * (1.0 - (fill_ratio - 0.35).abs().min(0.6)) * (contrast / 255.0);

                // Keep full word-line vertical framing so ascenders/descenders align naturally!
                let trimmed_w = max_rx - min_rx + 1;
                let mut framed = vec![false; trimmed_w * h];
                for ry in 0..h {
                    for rx in 0..trimmed_w {
                        framed[ry * trimmed_w + rx] = cmask[ry * cw + (min_rx + rx)];
                    }
                }
                let desc = if matches!(ch, 'g' | 'j' | 'p' | 'q' | 'y' | ',' | ';') {
                    0.20
                } else {
                    0.0
                };
                let replace = best.get(&ch).is_none_or(|(q, _)| quality > *q);
                if replace {
                    best.insert(
                        ch,
                        (
                            quality,
                            BinaryGlyph {
                                width: trimmed_w,
                                height: h,
                                mask: framed,
                                descent_ratio: desc,
                            },
                        ),
                    );
                }
            }
        }
    }

    best.into_iter().map(|(c, (_, g))| (c, g)).collect()
}

fn approx_char_weight(c: char) -> f64 {
    match c {
        'i' | 'l' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' => 0.45,
        'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' => 0.65,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 1.45,
        'A'..='Z' => 1.15,
        _ => 1.0,
    }
}

/// Trace a binary mask into closed integer-grid polygon contours in TrueType y-up coordinates.
/// Outer contours run clockwise (CW) and inner holes run counter-clockwise (CCW).
fn trace_contours_y_up(g: &BinaryGlyph, units_per_em: i32, baseline_offset_units: i32) -> (Vec<Vec<(i16, i16)>>, u16) {
    let w = g.width as i32;
    let h = g.height as i32;
    if w <= 0 || h <= 0 {
        return (Vec::new(), (units_per_em / 2) as u16);
    }
    let at = |x: i32, y: i32| -> bool {
        if x < 0 || y < 0 || x >= w || y >= h {
            false
        } else {
            g.mask[(y * w + x) as usize]
        }
    };

    // Build directed pixel boundary edges in y-up pixel grid (y_up = h - 1 - y_down).
    // For each foreground pixel covering [x, x+1] x [yu, yu+1], CW boundary keeps ink on the RIGHT:
    //   Top    (yu+1): (x, yu+1) -> (x+1, yu+1)  if pixel above (y-1) is empty
    //   Right  (x+1):  (x+1, yu+1) -> (x+1, yu) if pixel right (x+1) is empty
    //   Bottom (yu):   (x+1, yu) -> (x, yu)     if pixel below (y+1) is empty
    //   Left   (x):    (x, yu) -> (x, yu+1)     if pixel left (x-1) is empty
    let mut adj: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for yd in 0..h {
        let yu = h - 1 - yd;
        for x in 0..w {
            if !at(x, yd) {
                continue;
            }
            if !at(x, yd - 1) {
                adj.entry((x, yu + 1)).or_default().push((x + 1, yu + 1));
            }
            if !at(x + 1, yd) {
                adj.entry((x + 1, yu + 1)).or_default().push((x + 1, yu));
            }
            if !at(x, yd + 1) {
                adj.entry((x + 1, yu)).or_default().push((x, yu));
            }
            if !at(x - 1, yd) {
                adj.entry((x, yu)).or_default().push((x, yu + 1));
            }
        }
    }

    let mut raw_loops: Vec<Vec<(i32, i32)>> = Vec::new();
    while let Some((&start, _)) = adj.iter().find(|(_, v)| !v.is_empty()) {
        let mut loop_pts = vec![start];
        let first_next = adj.get_mut(&start).unwrap().pop().unwrap();
        let mut prev = start;
        let mut cur = first_next;
        let mut guard = 0usize;
        while cur != start && guard < 100_000 {
            guard += 1;
            loop_pts.push(cur);
            let Some(cands) = adj.get_mut(&cur) else {
                break;
            };
            if cands.is_empty() {
                break;
            }
            // Prefer right-most turn on saddle vertices to keep loops simple and non-crossing
            let dx = cur.0 - prev.0;
            let dy = cur.1 - prev.1;
            let next_idx = if cands.len() == 1 {
                0
            } else {
                // Right turn vector for (dx, dy) in y-up is (dy, -dx)
                let (rx, ry) = (dy, -dx);
                cands
                    .iter()
                    .position(|&(nx, ny)| (nx - cur.0, ny - cur.1) == (rx, ry))
                    .unwrap_or(0)
            };
            let next = cands.swap_remove(next_idx);
            prev = cur;
            cur = next;
        }
        if loop_pts.len() >= 4 {
            raw_loops.push(loop_pts);
        }
    }

    let scale = (units_per_em as f64 * 0.86) / (h as f64).max(1.0);
    let lsb_pad = 35.0;
    let y_shift = -(g.descent_ratio * units_per_em as f64) + baseline_offset_units as f64;

    let mut contours: Vec<Vec<(i16, i16)>> = Vec::new();
    let mut max_x_u: f64 = 0.0;
    for lp in raw_loops {
        let simplified = simplify_closed_loop(&lp, 0.55);
        if simplified.len() < 3 {
            continue;
        }
        let mut pts = Vec::with_capacity(simplified.len());
        for (px, py) in simplified {
            let fx = lsb_pad + px as f64 * scale;
            let fy = py as f64 * scale + y_shift;
            max_x_u = max_x_u.max(fx);
            pts.push((
                fx.round().clamp(-30000.0, 30000.0) as i16,
                fy.round().clamp(-30000.0, 30000.0) as i16,
            ));
        }
        // Remove consecutive duplicate quantized points
        pts.dedup();
        if pts.len() >= 2 && pts.first() == pts.last() {
            pts.pop();
        }
        if pts.len() >= 3 {
            contours.push(pts);
        }
    }

    let adv = (max_x_u + 55.0).clamp(180.0, (units_per_em * 2) as f64) as u16;
    (contours, adv)
}

fn simplify_closed_loop(pts: &[(i32, i32)], eps: f64) -> Vec<(i32, i32)> {
    // 1. Remove collinear points first
    let n = pts.len();
    let mut col: Vec<(i32, i32)> = Vec::with_capacity(n);
    for i in 0..n {
        let prev = pts[(i + n - 1) % n];
        let cur = pts[i];
        let next = pts[(i + 1) % n];
        let cross = (cur.0 - prev.0) * (next.1 - cur.1) - (cur.1 - prev.1) * (next.0 - cur.0);
        if cross != 0 {
            col.push(cur);
        }
    }
    if col.len() <= 4 {
        return col;
    }
    // 2. Mild Visvalingam/RDP pass keeping authentic micro-imperfections while pruning stair-steps
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(col.len());
    let m = col.len();
    for i in 0..m {
        let a = col[(i + m - 1) % m];
        let b = col[i];
        let c = col[(i + 1) % m];
        let area2 = ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() as f64;
        let base = (((c.0 - a.0).pow(2) + (c.1 - a.1).pow(2)) as f64).sqrt().max(1e-6);
        let dist = area2 / base;
        if dist >= eps || out.len() < 3 {
            out.push(b);
        }
    }
    if out.len() >= 3 { out } else { col }
}

/// Synthesize a valid TrueType `.ttf` binary from scanned character bitmaps.
pub fn generate_scanned_glyph_ttf(
    samples: &BTreeMap<char, BinaryGlyph>,
    family_name: &str,
) -> Result<SynthesizedFont, String> {
    if samples.is_empty() {
        return Err("No glyph bitmaps were captured from the scanned image.".into());
    }
    const UPM: i32 = 1000;
    let mut contour_map: BTreeMap<char, (Vec<Vec<(i16, i16)>>, u16)> = BTreeMap::new();
    for (&ch, bg) in samples {
        let cp = ch as u32;
        if cp <= 0x20 || cp > 0xFFFF {
            continue;
        }
        let (contours, adv) = trace_contours_y_up(bg, UPM, 0);
        if !contours.is_empty() {
            contour_map.insert(ch, (contours, adv));
        }
    }
    if contour_map.is_empty() {
        return Err("Scanned glyphs could not be vectorized into contours.".into());
    }
    assemble_sfnt_from_contours(&contour_map, family_name)
}

/// Generate a `.ttf` font using PDF vector path outlines intersecting OCR word boxes when
/// available (outlined vector text), falling back to raster contour tracing for scanned images.
pub fn generate_vector_aware_glyph_ttf(
    doc: &lopdf::Document,
    page_index: usize,
    frame: &CachedFrame,
    span_w_pt: f64,
    span_h_pt: f64,
    crop_offset_pt: (f64, f64),
    raw_lines: &[RawOcrLine],
    family_name: &str,
) -> Result<SynthesizedFont, String> {
    use pede_ef_core::ops::vectors::{list_page_vectors, PathSegment};

    const UPM: i32 = 1000;
    let mut contour_map: BTreeMap<char, (Vec<Vec<(i16, i16)>>, u16)> = BTreeMap::new();

    if let Ok(vectors) = list_page_vectors(doc, page_index) {
        let fw = frame.width.max(1) as f64;
        let fh = frame.height.max(1) as f64;
        let pt_per_px_x = span_w_pt / fw;
        let pt_per_px_y = span_h_pt / fh;

        for line in raw_lines {
            for word in &line.words {
                let chars: Vec<char> = word.text.trim().chars().collect();
                if chars.is_empty() || word.w_px < 2.0 || word.h_px < 3.0 {
                    continue;
                }
                let wx0_pt = crop_offset_pt.0 + word.x_px * pt_per_px_x;
                let wx1_pt = crop_offset_pt.0 + (word.x_px + word.w_px) * pt_per_px_x;
                let wy_top_pt = crop_offset_pt.1 + span_h_pt - word.y_px * pt_per_px_y;
                let wy_bot_pt = crop_offset_pt.1 + span_h_pt - (word.y_px + word.h_px) * pt_per_px_y;
                let wy_min = wy_bot_pt.min(wy_top_pt);
                let wy_max = wy_bot_pt.max(wy_top_pt);
                let span_x = (wx1_pt - wx0_pt).max(1.0);
                let n = chars.len() as f64;

                for (idx, ch) in chars.into_iter().enumerate() {
                    if ch as u32 <= 0x20 || ch as u32 > 0xFFFF || contour_map.contains_key(&ch) {
                        continue;
                    }
                    let cx0 = wx0_pt + (idx as f64 / n) * span_x;
                    let cx1 = wx0_pt + ((idx + 1) as f64 / n) * span_x;

                    // Collect small vector paths lying within this character cell
                    let hits: Vec<_> = vectors
                        .iter()
                        .filter(|v| {
                            let [vx, vy, vw, vh] = v.bbox_pt;
                            vw < span_w_pt * 0.45
                                && vh < span_h_pt * 0.45
                                && (vx + vw) >= cx0 - 1.5
                                && vx <= cx1 + 1.5
                                && (vy + vh) >= wy_min - 1.5
                                && vy <= wy_max + 1.5
                        })
                        .collect();
                    if hits.is_empty() {
                        continue;
                    }

                    let mut u_min_x = f64::MAX;
                    let mut u_min_y = f64::MAX;
                    let mut u_max_x = f64::MIN;
                    let mut u_max_y = f64::MIN;
                    for v in &hits {
                        u_min_x = u_min_x.min(v.bbox_pt[0]);
                        u_min_y = u_min_y.min(v.bbox_pt[1]);
                        u_max_x = u_max_x.max(v.bbox_pt[0] + v.bbox_pt[2]);
                        u_max_y = u_max_y.max(v.bbox_pt[1] + v.bbox_pt[3]);
                    }
                    let gh = (u_max_y - u_min_y).max(0.5);
                    let gw = (u_max_x - u_min_x).max(0.5);
                    let scale = 720.0 / gh;

                    let mut glyph_contours: Vec<Vec<(i16, i16)>> = Vec::new();
                    for v in hits {
                        let mut cur_loop: Vec<(i16, i16)> = Vec::new();
                        let mut cur_pt = (u_min_x, u_min_y);
                        let push_pt = |lp: &mut Vec<(i16, i16)>, x: f64, y: f64| {
                            let tx = (((x - u_min_x) * scale).round() + 40.0).clamp(0.0, 2000.0) as i16;
                            let ty = ((y - u_min_y) * scale).round().clamp(-300.0, 1200.0) as i16;
                            if lp.last().copied() != Some((tx, ty)) {
                                lp.push((tx, ty));
                            }
                        };
                        for seg in &v.segments {
                            match *seg {
                                PathSegment::MoveTo(x, y) => {
                                    if cur_loop.len() >= 3 {
                                        glyph_contours.push(std::mem::take(&mut cur_loop));
                                    } else {
                                        cur_loop.clear();
                                    }
                                    cur_pt = (x, y);
                                    push_pt(&mut cur_loop, x, y);
                                }
                                PathSegment::LineTo(x, y) => {
                                    cur_pt = (x, y);
                                    push_pt(&mut cur_loop, x, y);
                                }
                                PathSegment::CurveTo(cx1p, cy1p, cx2p, cy2p, ex, ey) => {
                                    let (sx, sy) = cur_pt;
                                    for step in 1..=4 {
                                        let t = (step as f64) / 4.0;
                                        let u = 1.0 - t;
                                        let px = u * u * u * sx
                                            + 3.0 * u * u * t * cx1p
                                            + 3.0 * u * t * t * cx2p
                                            + t * t * t * ex;
                                        let py = u * u * u * sy
                                            + 3.0 * u * u * t * cy1p
                                            + 3.0 * u * t * t * cy2p
                                            + t * t * t * ey;
                                        push_pt(&mut cur_loop, px, py);
                                    }
                                    cur_pt = (ex, ey);
                                }
                                PathSegment::Close => {
                                    if cur_loop.len() >= 3 {
                                        glyph_contours.push(std::mem::take(&mut cur_loop));
                                    } else {
                                        cur_loop.clear();
                                    }
                                }
                            }
                        }
                        if cur_loop.len() >= 3 {
                            glyph_contours.push(cur_loop);
                        }
                    }

                    if !glyph_contours.is_empty() {
                        let adv = ((gw * scale).round() + 80.0).clamp(240.0, 1400.0) as u16;
                        contour_map.insert(ch, (glyph_contours, adv));
                    }
                }
            }
        }
    }

    // Fill any remaining characters from raster contour tracing
    let bitmaps = extract_char_bitmaps_from_ocr(frame, raw_lines);
    for (ch, bg) in &bitmaps {
        let cp = *ch as u32;
        if cp <= 0x20 || cp > 0xFFFF || contour_map.contains_key(ch) {
            continue;
        }
        let (contours, adv) = trace_contours_y_up(bg, UPM, 0);
        if !contours.is_empty() {
            contour_map.insert(*ch, (contours, adv));
        }
    }

    if contour_map.is_empty() {
        return Err("No vector path outlines or scanned glyphs could be vectorized.".into());
    }
    assemble_sfnt_from_contours(&contour_map, family_name)
}

fn assemble_sfnt_from_contours(
    contour_map: &BTreeMap<char, (Vec<Vec<(i16, i16)>>, u16)>,
    family_name: &str,
) -> Result<SynthesizedFont, String> {
    const UPM: i32 = 1000;
    const ASCENT: i16 = 820;
    const DESCENT: i16 = -200;

    struct BuiltGlyph {
        codepoint: Option<u16>,
        contours: Vec<Vec<(i16, i16)>>,
        advance: u16,
    }

    let mut glyphs: Vec<BuiltGlyph> = Vec::new();
    glyphs.push(BuiltGlyph {
        codepoint: None,
        contours: vec![
            vec![(60, 0), (60, 700), (460, 700), (460, 0)],
            vec![(120, 60), (400, 60), (400, 640), (120, 640)],
        ],
        advance: 520,
    });
    glyphs.push(BuiltGlyph {
        codepoint: Some(0x0020),
        contours: Vec::new(),
        advance: 280,
    });

    let mut captured_chars: Vec<char> = Vec::new();
    for (&ch, (contours, adv)) in contour_map {
        captured_chars.push(ch);
        glyphs.push(BuiltGlyph {
            codepoint: Some(ch as u16),
            contours: contours.clone(),
            advance: *adv,
        });
    }

    // Encode `glyf` + `loca` (format 1: u32 offsets) + `hmtx`
    let mut glyf: Vec<u8> = Vec::new();
    let mut loca_offsets: Vec<u32> = Vec::with_capacity(glyphs.len() + 1);
    let mut hmtx: Vec<u8> = Vec::with_capacity(glyphs.len() * 4);
    let mut max_points: u16 = 0;
    let mut max_contours: u16 = 0;
    let mut max_adv: u16 = 0;
    let (mut g_xmin, mut g_ymin, mut g_xmax, mut g_ymax) = (i16::MAX, i16::MAX, i16::MIN, i16::MIN);

    for g in &glyphs {
        loca_offsets.push(glyf.len() as u32);
        max_adv = max_adv.max(g.advance);
        if g.contours.is_empty() {
            hmtx.extend_from_slice(&g.advance.to_be_bytes());
            hmtx.extend_from_slice(&0i16.to_be_bytes());
            continue;
        }
        let (mut xmin, mut ymin, mut xmax, mut ymax) = (i16::MAX, i16::MAX, i16::MIN, i16::MIN);
        let mut total_pts = 0usize;
        for c in &g.contours {
            total_pts += c.len();
            for &(x, y) in c {
                xmin = xmin.min(x);
                ymin = ymin.min(y);
                xmax = xmax.max(x);
                ymax = ymax.max(y);
            }
        }
        g_xmin = g_xmin.min(xmin);
        g_ymin = g_ymin.min(ymin);
        g_xmax = g_xmax.max(xmax);
        g_ymax = g_ymax.max(ymax);
        max_points = max_points.max(total_pts as u16);
        max_contours = max_contours.max(g.contours.len() as u16);

        hmtx.extend_from_slice(&g.advance.to_be_bytes());
        hmtx.extend_from_slice(&xmin.to_be_bytes());

        // Simple glyph header
        glyf.extend_from_slice(&(g.contours.len() as i16).to_be_bytes());
        glyf.extend_from_slice(&xmin.to_be_bytes());
        glyf.extend_from_slice(&ymin.to_be_bytes());
        glyf.extend_from_slice(&xmax.to_be_bytes());
        glyf.extend_from_slice(&ymax.to_be_bytes());

        let mut end_idx: i32 = -1;
        for c in &g.contours {
            end_idx += c.len() as i32;
            glyf.extend_from_slice(&(end_idx as u16).to_be_bytes());
        }
        // instructionLength = 0
        glyf.extend_from_slice(&0u16.to_be_bytes());

        // Flags: ON_CURVE_POINT (0x01) for every vertex, full i16 deltas for simplicity & exactness
        for _ in 0..total_pts {
            glyf.push(0x01);
        }
        // X delta coordinates (16-bit signed)
        let mut prev_x: i16 = 0;
        for c in &g.contours {
            for &(x, _) in c {
                let dx = x.wrapping_sub(prev_x);
                glyf.extend_from_slice(&dx.to_be_bytes());
                prev_x = x;
            }
        }
        // Y delta coordinates (16-bit signed)
        let mut prev_y: i16 = 0;
        for c in &g.contours {
            for &(_, y) in c {
                let dy = y.wrapping_sub(prev_y);
                glyf.extend_from_slice(&dy.to_be_bytes());
                prev_y = y;
            }
        }
        // Pad each glyph to 4-byte boundary for clean loca alignment
        while glyf.len() % 4 != 0 {
            glyf.push(0);
        }
    }
    loca_offsets.push(glyf.len() as u32);

    if g_xmin == i16::MAX {
        g_xmin = 0;
        g_ymin = 0;
        g_xmax = 500;
        g_ymax = 700;
    }

    let mut loca = Vec::with_capacity(loca_offsets.len() * 4);
    for off in loca_offsets {
        loca.extend_from_slice(&off.to_be_bytes());
    }

    let num_glyphs = glyphs.len() as u16;
    let cmap_pairs: Vec<(u16, u16)> = glyphs
        .iter()
        .enumerate()
        .filter_map(|(gid, g)| g.codepoint.map(|cp| (cp, gid as u16)))
        .collect();
    let cmap = build_cmap_from_pairs(&cmap_pairs);
    let head_pos_placeholder = build_head(UPM as u16, g_xmin, g_ymin, g_xmax, g_ymax);
    let hhea = build_hhea(ASCENT, DESCENT, max_adv, num_glyphs);
    let maxp = build_maxp(num_glyphs, max_points, max_contours);
    let first_ch = cmap_pairs.iter().map(|&(c, _)| c).min().unwrap_or(0x0020);
    let last_ch = cmap_pairs.iter().map(|&(c, _)| c).max().unwrap_or(0x007E);
    let avg_adv = if glyphs.is_empty() {
        500i16
    } else {
        (glyphs.iter().map(|g| g.advance as u64).sum::<u64>() / glyphs.len() as u64) as i16
    };
    let os2 = build_os2_raw(ASCENT, DESCENT, first_ch, last_ch, avg_adv);
    let name = build_name(family_name);
    let post = build_post();

    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head_pos_placeholder),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", name),
        (*b"post", post),
    ];
    tables.sort_by_key(|(tag, _)| *tag);

    let ttf_bytes = assemble_sfnt(&tables);
    Ok(SynthesizedFont {
        family_name: family_name.to_string(),
        ttf_bytes,
        captured_chars,
    })
}

fn build_cmap_from_pairs(pairs: &[(u16, u16)]) -> Vec<u8> {
    // Group contiguous (cp, gid) runs into format 4 segments + sentinel 0xFFFF
    let mut sorted = pairs.to_vec();
    sorted.sort_by_key(|&(cp, _)| cp);
    sorted.dedup_by_key(|p| p.0);

    let mut segs: Vec<(u16, u16, i16)> = Vec::new();
    for &(cp, gid) in &sorted {
        let delta = gid.wrapping_sub(cp) as i16;
        if let Some(last) = segs.last_mut() {
            if cp == last.1.saturating_add(1) && delta == last.2 {
                last.1 = cp;
                continue;
            }
        }
        segs.push((cp, cp, delta));
    }
    segs.push((0xFFFF, 0xFFFF, 1));

    let seg_count = segs.len() as u16;
    let seg_count_x2 = seg_count * 2;
    let mut search_range = 2u16;
    let mut entry_selector = 0u16;
    while search_range * 2 <= seg_count_x2 {
        search_range *= 2;
        entry_selector += 1;
    }
    let range_shift = seg_count_x2 - search_range;

    let mut sub = Vec::new();
    sub.extend_from_slice(&4u16.to_be_bytes()); // format 4
    let sub_len = 16 + segs.len() * 8;
    sub.extend_from_slice(&(sub_len as u16).to_be_bytes());
    sub.extend_from_slice(&0u16.to_be_bytes()); // language
    sub.extend_from_slice(&seg_count_x2.to_be_bytes());
    sub.extend_from_slice(&search_range.to_be_bytes());
    sub.extend_from_slice(&entry_selector.to_be_bytes());
    sub.extend_from_slice(&range_shift.to_be_bytes());
    for &(_, end, _) in &segs {
        sub.extend_from_slice(&end.to_be_bytes());
    }
    sub.extend_from_slice(&0u16.to_be_bytes()); // reservedPad
    for &(start, _, _) in &segs {
        sub.extend_from_slice(&start.to_be_bytes());
    }
    for &(_, _, delta) in &segs {
        sub.extend_from_slice(&delta.to_be_bytes());
    }
    for _ in &segs {
        sub.extend_from_slice(&0u16.to_be_bytes()); // idRangeOffset = 0
    }

    // cmap header with 2 subtable records pointing to the same format 4 subtable:
    // Platform 0 (Unicode BMP) + Platform 3 Encoding 1 (Windows Unicode BMP)
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes()); // version
    out.extend_from_slice(&2u16.to_be_bytes()); // numTables
    let offset = 4u32 + 2 * 8;
    // Record 0: Unicode (0, 3)
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&3u16.to_be_bytes());
    out.extend_from_slice(&offset.to_be_bytes());
    // Record 1: Windows Unicode BMP (3, 1)
    out.extend_from_slice(&3u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&offset.to_be_bytes());
    out.extend_from_slice(&sub);
    out
}

fn build_head(upm: u16, xmin: i16, ymin: i16, xmax: i16, ymax: i16) -> Vec<u8> {
    let mut b = Vec::with_capacity(54);
    b.extend_from_slice(&0x00010000u32.to_be_bytes()); // version 1.0
    b.extend_from_slice(&0x00010000u32.to_be_bytes()); // fontRevision
    b.extend_from_slice(&0u32.to_be_bytes()); // checkSumAdjustment (patched later)
    b.extend_from_slice(&0x5F0F3CF5u32.to_be_bytes()); // magicNumber
    b.extend_from_slice(&0x000Bu16.to_be_bytes()); // flags
    b.extend_from_slice(&upm.to_be_bytes());
    b.extend_from_slice(&0i64.to_be_bytes()); // created
    b.extend_from_slice(&0i64.to_be_bytes()); // modified
    b.extend_from_slice(&xmin.to_be_bytes());
    b.extend_from_slice(&ymin.to_be_bytes());
    b.extend_from_slice(&xmax.to_be_bytes());
    b.extend_from_slice(&ymax.to_be_bytes());
    b.extend_from_slice(&0u16.to_be_bytes()); // macStyle
    b.extend_from_slice(&8u16.to_be_bytes()); // lowestRecPPEM
    b.extend_from_slice(&2i16.to_be_bytes()); // fontDirectionHint
    b.extend_from_slice(&1i16.to_be_bytes()); // indexToLocFormat = 1 (long 32-bit loca)
    b.extend_from_slice(&0i16.to_be_bytes()); // glyphDataFormat
    b
}

fn build_hhea(ascent: i16, descent: i16, max_adv: u16, num_hmetrics: u16) -> Vec<u8> {
    let mut b = Vec::with_capacity(36);
    b.extend_from_slice(&0x00010000u32.to_be_bytes());
    b.extend_from_slice(&ascent.to_be_bytes());
    b.extend_from_slice(&descent.to_be_bytes());
    b.extend_from_slice(&0i16.to_be_bytes()); // lineGap
    b.extend_from_slice(&max_adv.to_be_bytes());
    b.extend_from_slice(&0i16.to_be_bytes()); // minLeftSideBearing
    b.extend_from_slice(&0i16.to_be_bytes()); // minRightSideBearing
    b.extend_from_slice(&(max_adv as i16).to_be_bytes()); // xMaxExtent
    b.extend_from_slice(&1i16.to_be_bytes()); // caretSlopeRise
    b.extend_from_slice(&0i16.to_be_bytes()); // caretSlopeRun
    b.extend_from_slice(&0i16.to_be_bytes()); // caretOffset
    b.extend_from_slice(&[0u8; 8]); // reserved
    b.extend_from_slice(&0i16.to_be_bytes()); // metricDataFormat
    b.extend_from_slice(&num_hmetrics.to_be_bytes());
    b
}

fn build_maxp(num_glyphs: u16, max_points: u16, max_contours: u16) -> Vec<u8> {
    let mut b = Vec::with_capacity(32);
    b.extend_from_slice(&0x00010000u32.to_be_bytes()); // version 1.0
    b.extend_from_slice(&num_glyphs.to_be_bytes());
    b.extend_from_slice(&max_points.to_be_bytes());
    b.extend_from_slice(&max_contours.to_be_bytes());
    b.extend_from_slice(&0u16.to_be_bytes()); // maxCompositePoints
    b.extend_from_slice(&0u16.to_be_bytes()); // maxCompositeContours
    b.extend_from_slice(&2u16.to_be_bytes()); // maxZones
    b.extend_from_slice(&0u16.to_be_bytes()); // maxTwilightPoints
    b.extend_from_slice(&0u16.to_be_bytes()); // maxStorage
    b.extend_from_slice(&0u16.to_be_bytes()); // maxFunctionDefs
    b.extend_from_slice(&0u16.to_be_bytes()); // maxInstructionDefs
    b.extend_from_slice(&0u16.to_be_bytes()); // maxStackElements
    b.extend_from_slice(&0u16.to_be_bytes()); // maxSizeOfInstructions
    b.extend_from_slice(&0u16.to_be_bytes()); // maxComponentElements
    b.extend_from_slice(&0u16.to_be_bytes()); // maxComponentDepth
    b
}

fn build_os2_raw(ascent: i16, descent: i16, first_ch: u16, last_ch: u16, avg_adv: i16) -> Vec<u8> {
    let mut b = Vec::with_capacity(96);
    b.extend_from_slice(&3u16.to_be_bytes()); // version 3
    b.extend_from_slice(&avg_adv.to_be_bytes());
    b.extend_from_slice(&400u16.to_be_bytes()); // usWeightClass (Regular)
    b.extend_from_slice(&5u16.to_be_bytes()); // usWidthClass (Medium)
    b.extend_from_slice(&0u16.to_be_bytes()); // fsType (installable)
    b.extend_from_slice(&650i16.to_be_bytes()); // ySubscriptXSize
    b.extend_from_slice(&600i16.to_be_bytes()); // ySubscriptYSize
    b.extend_from_slice(&0i16.to_be_bytes()); // ySubscriptXOffset
    b.extend_from_slice(&75i16.to_be_bytes()); // ySubscriptYOffset
    b.extend_from_slice(&650i16.to_be_bytes()); // ySuperscriptXSize
    b.extend_from_slice(&600i16.to_be_bytes()); // ySuperscriptYSize
    b.extend_from_slice(&0i16.to_be_bytes()); // ySuperscriptXOffset
    b.extend_from_slice(&350i16.to_be_bytes()); // ySuperscriptYOffset
    b.extend_from_slice(&50i16.to_be_bytes()); // yStrikeoutSize
    b.extend_from_slice(&300i16.to_be_bytes()); // yStrikeoutPosition
    b.extend_from_slice(&0i16.to_be_bytes()); // sFamilyClass
    b.extend_from_slice(&[0u8; 10]); // panose
    b.extend_from_slice(&1u32.to_be_bytes()); // ulUnicodeRange1 (Basic Latin)
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(b"PEDE"); // achVendID
    b.extend_from_slice(&0x0040u16.to_be_bytes()); // fsSelection (REGULAR)
    b.extend_from_slice(&first_ch.to_be_bytes());
    b.extend_from_slice(&last_ch.to_be_bytes());
    b.extend_from_slice(&ascent.to_be_bytes());
    b.extend_from_slice(&descent.to_be_bytes());
    b.extend_from_slice(&0i16.to_be_bytes()); // sTypoLineGap
    b.extend_from_slice(&(ascent.max(0) as u16).to_be_bytes()); // usWinAscent
    b.extend_from_slice(&((-descent).max(0) as u16).to_be_bytes()); // usWinDescent
    b.extend_from_slice(&1u32.to_be_bytes()); // ulCodePageRange1 (Latin 1)
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&500i16.to_be_bytes()); // sxHeight
    b.extend_from_slice(&700i16.to_be_bytes()); // sCapHeight
    b.extend_from_slice(&0u16.to_be_bytes()); // usDefaultChar
    b.extend_from_slice(&0x0020u16.to_be_bytes()); // usBreakChar
    b.extend_from_slice(&0u16.to_be_bytes()); // usMaxContext
    b
}

fn build_name(family_name: &str) -> Vec<u8> {
    let clean_ps: String = family_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let ps_name = if clean_ps.is_empty() {
        "PedeEfScanFont".to_string()
    } else {
        clean_ps
    };
    let entries: [(u16, &str); 6] = [
        (1, family_name),
        (2, "Regular"),
        (3, family_name),
        (4, family_name),
        (5, "Version 1.0 pede-ef OCR"),
        (6, ps_name.as_str()),
    ];

    let mut records: Vec<(u16, u16, u16, u16, Vec<u8>)> = Vec::new();
    for (name_id, text) in entries {
        // Windows UTF-16BE (platform 3, encoding 1, lang 0x0409)
        let mut utf16 = Vec::with_capacity(text.len() * 2);
        for u in text.encode_utf16() {
            utf16.extend_from_slice(&u.to_be_bytes());
        }
        records.push((3, 1, 0x0409, name_id, utf16));
    }
    records.sort_by_key(|r| (r.0, r.1, r.2, r.3));

    let count = records.len() as u16;
    let string_offset = 6 + count * 12;
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes()); // format 0
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&string_offset.to_be_bytes());

    let mut str_blob = Vec::new();
    for (plat, enc, lang, nid, bytes) in records {
        let off = str_blob.len() as u16;
        let len = bytes.len() as u16;
        out.extend_from_slice(&plat.to_be_bytes());
        out.extend_from_slice(&enc.to_be_bytes());
        out.extend_from_slice(&lang.to_be_bytes());
        out.extend_from_slice(&nid.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&off.to_be_bytes());
        str_blob.extend_from_slice(&bytes);
    }
    out.extend_from_slice(&str_blob);
    out
}

fn build_post() -> Vec<u8> {
    let mut b = Vec::with_capacity(32);
    b.extend_from_slice(&0x00030000u32.to_be_bytes()); // format 3.0 (no glyph names)
    b.extend_from_slice(&0i32.to_be_bytes()); // italicAngle
    b.extend_from_slice(&(-100i16).to_be_bytes()); // underlinePosition
    b.extend_from_slice(&50i16.to_be_bytes()); // underlineThickness
    b.extend_from_slice(&0u32.to_be_bytes()); // isFixedPitch
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b
}

fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i] as u32;
        let b1 = *data.get(i + 1).unwrap_or(&0) as u32;
        let b2 = *data.get(i + 2).unwrap_or(&0) as u32;
        let b3 = *data.get(i + 3).unwrap_or(&0) as u32;
        sum = sum.wrapping_add((b0 << 24) | (b1 << 16) | (b2 << 8) | b3);
        i += 4;
    }
    sum
}

fn assemble_sfnt(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let num_tables = tables.len() as u16;
    let mut search_range = 16u16;
    let mut entry_selector = 0u16;
    while search_range * 2 <= num_tables * 16 {
        search_range *= 2;
        entry_selector += 1;
    }
    let range_shift = num_tables * 16 - search_range;

    let mut out = Vec::new();
    out.extend_from_slice(&0x00010000u32.to_be_bytes()); // sfntVersion (TrueType)
    out.extend_from_slice(&num_tables.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());

    let mut offset = 12 + tables.len() * 16;
    let mut head_file_offset = None;
    for (tag, data) in tables {
        if tag == b"head" {
            head_file_offset = Some(offset);
        }
        let csum = sfnt_checksum(data);
        out.extend_from_slice(tag);
        out.extend_from_slice(&csum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let padded = (data.len() + 3) & !3;
        offset += padded;
    }
    for (_, data) in tables {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    if let Some(hof) = head_file_offset {
        let total = sfnt_checksum(&out);
        let adj = 0xB1B0AFBAu32.wrapping_sub(total);
        out[hof + 8..hof + 12].copy_from_slice(&adj.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod vector_tests {
    use super::*;
    use crate::OcrWordBox;
    use lopdf::{Dictionary, Object, Stream};

    #[test]
    fn generate_vector_aware_ttf_extracts_pdf_path_outlines() {
        let mut doc = lopdf::Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let content_bytes = b"0 0 0 rg 25 40 m 55 40 l 55 80 l 25 80 l h f".to_vec();
        let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content_bytes)));
        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(pages_id));
        page.set(
            "MediaBox",
            Object::Array(vec![0.into(), 0.into(), 200.into(), 100.into()]),
        );
        page.set("Contents", Object::Reference(content_id));
        let pid = doc.add_object(Object::Dictionary(page));
        let mut pages = Dictionary::new();
        pages.set("Type", Object::Name(b"Pages".to_vec()));
        pages.set("Kids", Object::Array(vec![Object::Reference(pid)]));
        pages.set("Count", Object::Integer(1));
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let mut cat = Dictionary::new();
        cat.set("Type", Object::Name(b"Catalog".to_vec()));
        cat.set("Pages", Object::Reference(pages_id));
        let cat_id = doc.add_object(Object::Dictionary(cat));
        doc.trailer.set("Root", Object::Reference(cat_id));

        let frame = CachedFrame {
            width: 200,
            height: 100,
            rgba: vec![255u8; 200 * 100 * 4],
            used_pdfium: false,
        };
        // Word box covers PDF x=[20..60], y=[20..90] -> raster top y_px=10..80
        let raw_lines = vec![RawOcrLine {
            words: vec![OcrWordBox {
                text: "A".into(),
                x_px: 20.0,
                y_px: 10.0,
                w_px: 40.0,
                h_px: 70.0,
            }],
        }];
        let font = generate_vector_aware_glyph_ttf(
            &doc,
            0,
            &frame,
            200.0,
            100.0,
            (0.0, 0.0),
            &raw_lines,
            "VectorTestFont",
        )
        .expect("should synthesize vector font");
        assert_eq!(&font.ttf_bytes[0..4], &0x00010000u32.to_be_bytes());
        assert!(font.captured_chars.contains(&'A'));
    }
}
