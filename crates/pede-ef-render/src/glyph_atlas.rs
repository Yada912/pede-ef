//! Cropped-glyph image atlas builder and background patch cloner ("photoshopping" scanned text).
//!
//! Used by OCR Mode 3 (`CroppedGlyphAtlas`):
//! 1. Samples local paper background RGB around each scanned word/character crop.
//! 2. Removes paper background pixels cleanly with paper-color decontamination (no white halos).
//! 3. Clones surrounding clean background texture via 4-edge bilinear interpolation + matched grain.
//! 4. Lets future text edits in that field re-compose arbitrary strings from the captured character sprites
//!    preserving per-character vertical alignment and aspect ratio.

use crate::{CachedFrame, RawOcrLine};
use image::{ImageEncoder, Rgba, RgbaImage};
use std::collections::BTreeMap;
use std::io::Cursor;

#[derive(Debug, Clone)]
pub struct CroppedGlyphSprite {
    pub ch: char,
    pub width: u32,
    pub height: u32,
    /// Straight RGBA8 pixels with background removed (transparent paper, preserved ink).
    pub rgba: Vec<u8>,
    pub advance_ratio: f32,
    /// Normalized vertical offset (`0.0` = top of line box, `1.0` = bottom).
    pub y_offset_ratio: f32,
    /// Normalized vertical height relative to word box height (`0.05..=1.0`).
    pub height_ratio: f32,
}

#[derive(Debug, Clone)]
pub struct ScannedGlyphAtlas {
    pub id: u64,
    pub name: String,
    pub source_page: usize,
    pub dpi: u32,
    pub avg_ink_rgb: [u8; 3],
    pub avg_bg_rgb: [u8; 3],
    pub glyphs: BTreeMap<char, CroppedGlyphSprite>,
}

fn sample_pixel(frame: &CachedFrame, x: u32, y: u32) -> [u8; 3] {
    let px = x.min(frame.width.saturating_sub(1));
    let py = y.min(frame.height.saturating_sub(1));
    let idx = ((py * frame.width + px) * 4) as usize;
    if idx + 2 < frame.rgba.len() {
        [frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]]
    } else {
        [255, 255, 255]
    }
}

fn color_dist(a: [u8; 3], b: [u8; 3]) -> f32 {
    let dr = a[0] as f32 - b[0] as f32;
    let dg = a[1] as f32 - b[1] as f32;
    let db = a[2] as f32 - b[2] as f32;
    (dr * dr + dg * dg + db * db).sqrt()
}

fn estimate_border_bg_rgb(frame: &CachedFrame, x0: u32, y0: u32, x1: u32, y1: u32) -> [u8; 3] {
    let mut samples = Vec::new();
    for x in x0..=x1 {
        samples.push(sample_pixel(frame, x, y0));
        samples.push(sample_pixel(frame, x, y1));
    }
    for y in y0..=y1 {
        samples.push(sample_pixel(frame, x0, y));
        samples.push(sample_pixel(frame, x1, y));
    }
    if samples.is_empty() {
        return [255, 255, 255];
    }
    // Use upper luminance half so touching ink pixels don't darken estimated paper tone
    samples.sort_by_key(|rgb| rgb[0] as u32 + rgb[1] as u32 + rgb[2] as u32);
    let tail = &samples[samples.len() / 2..];
    let n = tail.len().max(1) as u32;
    let sr: u32 = tail.iter().map(|c| c[0] as u32).sum();
    let sg: u32 = tail.iter().map(|c| c[1] as u32).sum();
    let sb: u32 = tail.iter().map(|c| c[2] as u32).sum();
    [(sr / n) as u8, (sg / n) as u8, (sb / n) as u8]
}

fn approx_char_weight(c: char) -> f64 {
    match c {
        'i' | 'l' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' => 0.45,
        'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' | '-' => 0.65,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 1.45,
        'A'..='Z' => 1.15,
        _ => 1.0,
    }
}

/// Matte + decontaminate a foreground ink pixel against local `bg_rgb` so semi-transparent
/// edge pixels don't keep bright paper halos when composited onto cloned backgrounds.
fn matte_pixel(px: [u8; 3], bg_rgb: [u8; 3]) -> ([u8; 4], f32) {
    let dist = color_dist(px, bg_rgb);
    let low = 16.0_f32;
    let high = 56.0_f32;
    if dist <= low {
        return ([0, 0, 0, 0], dist);
    }
    if dist >= high {
        return ([px[0], px[1], px[2], 255], dist);
    }
    let a = ((dist - low) / (high - low)).clamp(0.05, 1.0);
    let decontam = |c: u8, bg: u8| -> u8 {
        let val = (c as f32 - (1.0 - a) * bg as f32) / a;
        val.round().clamp(0.0, 255.0) as u8
    };
    (
        [
            decontam(px[0], bg_rgb[0]),
            decontam(px[1], bg_rgb[1]),
            decontam(px[2], bg_rgb[2]),
            (a * 255.0).round().clamp(1.0, 254.0) as u8,
        ],
        dist,
    )
}

/// Crop each recognized character into a background-removed transparent RGBA sprite sheet.
/// Uses weighted ink-projection valley cutting, tight 1px-padded bounds, baseline height ratios,
/// and quality selection so the cleanest example of each letter is retained.
pub fn build_glyph_atlas_from_ocr(
    frame: &CachedFrame,
    raw_lines: &[RawOcrLine],
    page_index: usize,
    dpi: u32,
    id: u64,
    name: String,
) -> ScannedGlyphAtlas {
    let mut best: BTreeMap<char, (f64, CroppedGlyphSprite)> = BTreeMap::new();
    let mut ink_sum = [0u64; 3];
    let mut ink_cnt = 0u64;
    let mut bg_sum = [0u64; 3];
    let mut bg_cnt = 0u64;

    let fw = frame.width.max(1);
    let fh = frame.height.max(1);

    for line in raw_lines {
        for word in &line.words {
            let chars: Vec<char> = word.text.chars().filter(|c| !c.is_whitespace()).collect();
            if chars.is_empty() || word.w_px < 2.0 || word.h_px < 3.0 {
                continue;
            }
            let wx0 = (word.x_px.floor().max(0.0) as u32).min(fw - 1);
            let wy0 = (word.y_px.floor().max(0.0) as u32).min(fh - 1);
            let wx1 = ((word.x_px + word.w_px).ceil().max(1.0) as u32).min(fw);
            let wy1 = ((word.y_px + word.h_px).ceil().max(1.0) as u32).min(fh);
            if wx1 <= wx0 + 1 || wy1 <= wy0 + 1 {
                continue;
            }

            let bg_rgb = estimate_border_bg_rgb(
                frame,
                wx0.saturating_sub(2),
                wy0.saturating_sub(2),
                wx1.min(fw - 1),
                wy1.min(fh - 1),
            );
            bg_sum[0] += bg_rgb[0] as u64;
            bg_sum[1] += bg_rgb[1] as u64;
            bg_sum[2] += bg_rgb[2] as u64;
            bg_cnt += 1;

            let word_w = (wx1 - wx0) as usize;
            let ch_h = (wy1 - wy0) as usize;

            // Compute column ink mass to place cut boundaries in white valleys between letters
            let mut col_ink = vec![0.0_f32; word_w];
            let mut max_dist = 0.0_f32;
            for dy in 0..ch_h {
                for dx in 0..word_w {
                    let d = color_dist(sample_pixel(frame, wx0 + dx as u32, wy0 + dy as u32), bg_rgb);
                    max_dist = max_dist.max(d);
                    if d > 20.0 {
                        col_ink[dx] += d;
                    }
                }
            }
            if max_dist < 24.0 {
                continue;
            }

            let weights: Vec<f64> = chars.iter().map(|&c| approx_char_weight(c)).collect();
            let total_wt: f64 = weights.iter().sum::<f64>().max(1.0);
            let mut cuts = Vec::with_capacity(chars.len() + 1);
            cuts.push(0usize);
            let mut accum = 0.0;
            for &wt in weights.iter().take(chars.len().saturating_sub(1)) {
                accum += wt;
                let ideal = ((accum / total_wt) * word_w as f64).round() as usize;
                let prev = *cuts.last().unwrap();
                let search_r = ((word_w as f64 / chars.len() as f64) * 0.30).round().max(1.0) as usize;
                let lo = ideal.saturating_sub(search_r).max(prev + 1);
                let hi = (ideal + search_r).min(word_w.saturating_sub(1));
                let mut best_x = ideal.clamp(lo, hi.max(lo));
                let mut best_score = f32::MAX;
                for x in lo..=hi {
                    let dist_pen = (x.abs_diff(ideal) as f32) * 18.0;
                    let score = col_ink[x] + dist_pen;
                    if score < best_score {
                        best_score = score;
                        best_x = x;
                    }
                }
                cuts.push(best_x);
            }
            cuts.push(word_w);

            for (idx, &ch) in chars.iter().enumerate() {
                let sx = cuts[idx];
                let ex = cuts[idx + 1];
                if ex <= sx {
                    continue;
                }
                let span_cw = ex - sx;

                // Matte into buffer and find tight opaque ink bounding box
                let mut raw_buf = vec![[0u8; 4]; span_cw * ch_h];
                let (mut min_x, mut max_x) = (span_cw, 0usize);
                let (mut min_y, mut max_y) = (ch_h, 0usize);
                let mut ink_px = 0usize;
                let mut sum_d = 0.0_f64;

                for dy in 0..ch_h {
                    for dx in 0..span_cw {
                        let px = sample_pixel(frame, wx0 + (sx + dx) as u32, wy0 + dy as u32);
                        let (rgba4, d) = matte_pixel(px, bg_rgb);
                        raw_buf[dy * span_cw + dx] = rgba4;
                        if rgba4[3] > 24 {
                            ink_px += 1;
                            sum_d += d as f64;
                            min_x = min_x.min(dx);
                            max_x = max_x.max(dx);
                            min_y = min_y.min(dy);
                            max_y = max_y.max(dy);
                            if rgba4[3] >= 200 {
                                ink_sum[0] += px[0] as u64;
                                ink_sum[1] += px[1] as u64;
                                ink_sum[2] += px[2] as u64;
                                ink_cnt += 1;
                            }
                        }
                    }
                }
                if ink_px == 0 || max_x < min_x || max_y < min_y {
                    continue;
                }

                // Keep a 1px transparent padding border for crisp CatmullRom scaling & clean edges
                let ink_w = max_x - min_x + 1;
                let ink_h = max_y - min_y + 1;
                let out_w = (ink_w + 2) as u32;
                let out_h = (ink_h + 2) as u32;
                let mut rgba = vec![0u8; (out_w * out_h * 4) as usize];
                for dy in 0..ink_h {
                    for dx in 0..ink_w {
                        let c = raw_buf[(min_y + dy) * span_cw + (min_x + dx)];
                        let dst = (((dy + 1) * out_w as usize + (dx + 1)) * 4) as usize;
                        rgba[dst..dst + 4].copy_from_slice(&c);
                    }
                }

                let mean_contrast = sum_d / ink_px as f64;
                let quality = (ink_h as f64) * mean_contrast;
                let replace = best.get(&ch).is_none_or(|(q, _)| quality > *q);
                if replace {
                    let y_offset_ratio = ((min_y as f32) / ch_h as f32).clamp(0.0, 0.92);
                    let height_ratio = ((ink_h as f32) / ch_h as f32).clamp(0.08, 1.0);
                    best.insert(
                        ch,
                        (
                            quality,
                            CroppedGlyphSprite {
                                ch,
                                width: out_w,
                                height: out_h,
                                rgba,
                                advance_ratio: (ink_w as f32 / ink_h.max(1) as f32).clamp(0.22, 1.45),
                                y_offset_ratio,
                                height_ratio,
                            },
                        ),
                    );
                }
            }
        }
    }

    let glyphs = best.into_iter().map(|(ch, (_, sp))| (ch, sp)).collect();
    let avg_ink_rgb = if ink_cnt > 0 {
        [
            (ink_sum[0] / ink_cnt) as u8,
            (ink_sum[1] / ink_cnt) as u8,
            (ink_sum[2] / ink_cnt) as u8,
        ]
    } else {
        [20, 20, 20]
    };
    let avg_bg_rgb = if bg_cnt > 0 {
        [
            (bg_sum[0] / bg_cnt) as u8,
            (bg_sum[1] / bg_cnt) as u8,
            (bg_sum[2] / bg_cnt) as u8,
        ]
    } else {
        [255, 255, 255]
    };

    ScannedGlyphAtlas {
        id,
        name,
        source_page: page_index,
        dpi,
        avg_ink_rgb,
        avg_bg_rgb,
        glyphs,
    }
}

/// Crop a full scanned text region cleanly with background removed & edges decontaminated,
/// preserving exact scanned appearance immediately after Mode 3 OCR.
pub fn extract_clean_line_crop_png(
    frame: &CachedFrame,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
) -> Option<Vec<u8>> {
    let fw = frame.width;
    let fh = frame.height;
    if fw == 0 || fh == 0 || w < 2 || h < 2 {
        return None;
    }
    let rx0 = x0.min(fw - 1);
    let ry0 = y0.min(fh - 1);
    let rx1 = (rx0 + w).min(fw);
    let ry1 = (ry0 + h).min(fh);
    let cw = rx1.saturating_sub(rx0).max(2);
    let ch = ry1.saturating_sub(ry0).max(2);
    let bg_rgb = estimate_border_bg_rgb(
        frame,
        rx0.saturating_sub(2),
        ry0.saturating_sub(2),
        rx1.min(fw - 1),
        ry1.min(fh - 1),
    );
    let mut img = RgbaImage::new(cw, ch);
    let mut any_ink = false;
    for dy in 0..ch {
        for dx in 0..cw {
            let px = sample_pixel(frame, rx0 + dx, ry0 + dy);
            let (rgba4, _) = matte_pixel(px, bg_rgb);
            if rgba4[3] > 24 {
                any_ink = true;
            }
            img.put_pixel(dx, dy, Rgba(rgba4));
        }
    }
    if !any_ink {
        return None;
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(Cursor::new(&mut png))
        .write_image(&img.into_raw(), cw, ch, image::ColorType::Rgba8.into())
        .ok()?;
    Some(png)
}

/// Clone clean nearby paper background texture over a word/block rectangle using
/// 4-edge bilinear interpolation + matched subtle spatial grain (zero diagonal striping).
pub fn clone_background_patch_for_rect(
    frame: &CachedFrame,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let w = w.max(2);
    let h = h.max(2);
    let fw = frame.width.max(1);
    let fh = frame.height.max(1);
    let rx0 = x0.min(fw - 1);
    let ry0 = y0.min(fh - 1);
    let rx1 = (rx0 + w).min(fw);
    let ry1 = (ry0 + h).min(fh);
    let border_bg = estimate_border_bg_rgb(
        frame,
        rx0.saturating_sub(3),
        ry0.saturating_sub(3),
        rx1.min(fw - 1),
        ry1.min(fh - 1),
    );

    let clean_or_fallback = |px: u32, py: u32| -> [u8; 3] {
        let c = sample_pixel(frame, px, py);
        if color_dist(c, border_bg) <= 24.0 {
            c
        } else {
            border_bg
        }
    };

    let ty = ry0.saturating_sub(2);
    let by = ry1.min(fh - 1);
    let lx = rx0.saturating_sub(2);
    let rrx = rx1.min(fw - 1);

    let top_strip: Vec<[u8; 3]> = (0..w)
        .map(|dx| clean_or_fallback((rx0 + dx).min(fw - 1), ty))
        .collect();
    let bot_strip: Vec<[u8; 3]> = (0..w)
        .map(|dx| clean_or_fallback((rx0 + dx).min(fw - 1), by))
        .collect();
    let left_strip: Vec<[u8; 3]> = (0..h)
        .map(|dy| clean_or_fallback(lx, (ry0 + dy).min(fh - 1)))
        .collect();
    let right_strip: Vec<[u8; 3]> = (0..h)
        .map(|dy| clean_or_fallback(rrx, (ry0 + dy).min(fh - 1)))
        .collect();

    // Measure subtle paper grain amplitude from clean top/bottom strip differences
    let mut grain_accum = 0.0_f32;
    let mut grain_n = 0usize;
    for win in top_strip.windows(2).chain(bot_strip.windows(2)) {
        let d = (win[0][0] as f32 - win[1][0] as f32).abs();
        grain_accum += d;
        grain_n += 1;
    }
    let grain_amp = if grain_n > 0 {
        (grain_accum / grain_n as f32).clamp(0.0, 4.5)
    } else {
        0.5
    };

    let mut out_img = RgbaImage::new(w, h);
    let wm1 = (w - 1).max(1) as f32;
    let hm1 = (h - 1).max(1) as f32;

    for dy in 0..h {
        let v = dy as f32 / hm1;
        let cl = left_strip[dy as usize];
        let cr = right_strip[dy as usize];
        for dx in 0..w {
            let u = dx as f32 / wm1;
            let ct = top_strip[dx as usize];
            let cb = bot_strip[dx as usize];

            // Spatial noise hash for natural paper grain
            let mut hval = (dx.wrapping_mul(374761393)).wrapping_add(dy.wrapping_mul(668265263));
            hval = (hval ^ (hval >> 13)).wrapping_mul(1274126177);
            let grain = (((hval & 0xFF) as f32 / 127.5) - 1.0) * grain_amp;

            let blend = |ch: usize| -> u8 {
                let horiz = cl[ch] as f32 * (1.0 - u) + cr[ch] as f32 * u;
                let vert = ct[ch] as f32 * (1.0 - v) + cb[ch] as f32 * v;
                let val = 0.5 * horiz + 0.5 * vert + grain;
                val.round().clamp(0.0, 255.0) as u8
            };
            out_img.put_pixel(dx, dy, Rgba([blend(0), blend(1), blend(2), 255]));
        }
    }

    let mut png = Vec::new();
    let _ = image::codecs::png::PngEncoder::new(Cursor::new(&mut png)).write_image(
        &out_img.into_raw(),
        w,
        h,
        image::ColorType::Rgba8.into(),
    );
    png
}

/// Compose a transparent RGBA PNG string from captured `CroppedGlyphSprite`s, preserving
/// each character's natural height proportion and baseline y-offset.
pub fn render_atlas_text_to_png(
    atlas: &ScannedGlyphAtlas,
    text: &str,
    target_height_px: u32,
) -> Option<(Vec<u8>, u32, u32)> {
    let th = target_height_px.clamp(8, 240);
    if text.is_empty() {
        return None;
    }

    let space_w = ((th as f32) * 0.34).round().max(3.0) as u32;
    let mut cursor_x = 0u32;
    let mut placements: Vec<(u32, u32, u32, u32, &CroppedGlyphSprite)> = Vec::new();
    let mut any_glyph = false;

    for ch in text.chars() {
        if ch.is_whitespace() {
            cursor_x += space_w;
            continue;
        }
        let sprite = atlas.glyphs.get(&ch).or_else(|| {
            let alt = if ch.is_ascii_lowercase() {
                ch.to_ascii_uppercase()
            } else {
                ch.to_ascii_lowercase()
            };
            atlas.glyphs.get(&alt)
        });
        if let Some(sp) = sprite {
            any_glyph = true;
            let gh = ((th as f32) * sp.height_ratio.clamp(0.08, 1.0))
                .round()
                .max(2.0) as u32;
            let y_off = ((th as f32) * sp.y_offset_ratio.clamp(0.0, 0.92))
                .round()
                .clamp(0.0, (th.saturating_sub(gh)) as f32) as u32;
            let gw = ((gh as f32) * (sp.width as f32 / sp.height.max(1) as f32))
                .round()
                .max(2.0) as u32;
            placements.push((cursor_x, y_off, gw, gh, sp));
            cursor_x += gw.saturating_sub(1).max(2) + 1;
        } else {
            cursor_x += space_w;
        }
    }

    if !any_glyph || cursor_x == 0 {
        return None;
    }

    let total_w = (cursor_x + 2).max(4);
    let mut canvas = RgbaImage::from_pixel(total_w, th, Rgba([0, 0, 0, 0]));
    for (x_off, y_off, gw, gh, sp) in placements {
        if let Some(src) = RgbaImage::from_raw(sp.width, sp.height, sp.rgba.clone()) {
            let scaled = image::imageops::resize(
                &src,
                gw,
                gh,
                image::imageops::FilterType::CatmullRom,
            );
            image::imageops::overlay(&mut canvas, &scaled, x_off as i64, y_off as i64);
        }
    }

    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(Cursor::new(&mut png))
        .write_image(
            &canvas.into_raw(),
            total_w,
            th,
            image::ColorType::Rgba8.into(),
        )
        .ok()?;
    Some((png, total_w, th))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OcrWordBox;

    #[test]
    fn glyph_atlas_crops_clones_bg_and_composes_png() {
        let fw = 120u32;
        let fh = 60u32;
        let mut rgba = vec![0u8; (fw * fh * 4) as usize];
        for y in 0..fh {
            for x in 0..fw {
                let idx = ((y * fw + x) * 4) as usize;
                let mut rgb = [245u8, 240u8, 230u8];
                // "A" in x=24..36, y=18..40 and a small period '.' in x=44..48, y=36..40
                let in_a = x >= 24 && x <= 36 && y >= 18 && y <= 40 && (x <= 27 || x >= 33 || y <= 22 || (y >= 28 && y <= 31));
                let in_dot = x >= 44 && x <= 48 && y >= 36 && y <= 40;
                if in_a || in_dot {
                    rgb = [22, 24, 28];
                }
                rgba[idx] = rgb[0];
                rgba[idx + 1] = rgb[1];
                rgba[idx + 2] = rgb[2];
                rgba[idx + 3] = 255;
            }
        }
        let frame = CachedFrame {
            width: fw,
            height: fh,
            rgba,
            used_pdfium: false,
        };
        let raw_lines = vec![RawOcrLine {
            words: vec![OcrWordBox {
                text: "A.".into(),
                x_px: 20.0,
                y_px: 15.0,
                w_px: 34.0,
                h_px: 28.0,
            }],
        }];

        let atlas = build_glyph_atlas_from_ocr(&frame, &raw_lines, 0, 240, 1, "TestAtlas".into());
        assert!(atlas.glyphs.contains_key(&'A'));
        assert!(atlas.glyphs.contains_key(&'.'));
        let sp_a = &atlas.glyphs[&'A'];
        let sp_dot = &atlas.glyphs[&'.'];
        assert_eq!(sp_a.rgba[3], 0);
        assert!(sp_a.rgba.chunks_exact(4).any(|px| px[3] > 200));
        // Period height ratio must stay much shorter than 'A' and sit lower down
        assert!(sp_dot.height_ratio < sp_a.height_ratio * 0.5);
        assert!(sp_dot.y_offset_ratio > 0.5);

        let patch_png = clone_background_patch_for_rect(&frame, 20, 15, 40, 28);
        assert_eq!(&patch_png[0..4], b"\x89PNG");
        let patch_img = image::load_from_memory(&patch_png).expect("valid patch PNG").to_rgba8();
        assert_eq!(patch_img.width(), 40);
        assert_eq!(patch_img.height(), 28);
        assert!(patch_img.get_pixel(10, 10)[0] > 220);

        let composed = render_atlas_text_to_png(&atlas, "A.A", 32).expect("composed PNG");
        assert_eq!(&composed.0[0..4], b"\x89PNG");
        assert_eq!(composed.2, 32);
        assert!(composed.1 > 20);
    }
}
