use crate::error::{CoreError, Result};
use crate::ops::pages::PaperSize;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::{flip_horizontal, rotate180, rotate270, rotate90, FilterType};
use image::{ColorType, DynamicImage, ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum ScanFilterPreset {
    Original,
    Lighten,
    #[default]
    DocumentMagic,
    BlackAndWhite,
    Grayscale,
}

impl ScanFilterPreset {
    pub fn label(self) -> &'static str {
        match self {
            ScanFilterPreset::Original => "Original",
            ScanFilterPreset::Lighten => "Lighten",
            ScanFilterPreset::DocumentMagic => "Magic Color",
            ScanFilterPreset::BlackAndWhite => "Crisp B&W",
            ScanFilterPreset::Grayscale => "Grayscale",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            ScanFilterPreset::Original,
            ScanFilterPreset::Lighten,
            ScanFilterPreset::DocumentMagic,
            ScanFilterPreset::BlackAndWhite,
            ScanFilterPreset::Grayscale,
        ]
    }
}

/// Normalized quadrilateral corners in order `[TL, TR, BR, BL]` within `[0.0..=1.0]`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct ScanQuad {
    pub corners: [[f32; 2]; 4],
}

impl Default for ScanQuad {
    fn default() -> Self {
        Self::default_full()
    }
}

impl ScanQuad {
    pub fn default_full() -> Self {
        Self {
            corners: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        }
    }

    pub fn default_inset() -> Self {
        Self {
            corners: [[0.08, 0.08], [0.92, 0.08], [0.92, 0.92], [0.08, 0.92]],
        }
    }

    pub fn clamped(self) -> Self {
        let mut c = self.corners;
        for pt in &mut c {
            pt[0] = pt[0].clamp(0.0, 1.0);
            pt[1] = pt[1].clamp(0.0, 1.0);
        }
        Self { corners: c }
    }

    pub fn is_valid_convex(self) -> bool {
        let c = self.clamped().corners;
        let mut sign = 0i8;
        let mut area2 = 0.0f64;
        for i in 0..4 {
            let a = c[i];
            let b = c[(i + 1) % 4];
            let d = c[(i + 2) % 4];
            area2 += (a[0] as f64) * (b[1] as f64) - (b[0] as f64) * (a[1] as f64);
            let abx = (b[0] - a[0]) as f64;
            let aby = (b[1] - a[1]) as f64;
            let bcx = (d[0] - b[0]) as f64;
            let bcy = (d[1] - b[1]) as f64;
            if abx.hypot(aby) < 0.05 {
                return false;
            }
            let cross = abx * bcy - aby * bcx;
            if cross.abs() < 1e-4 {
                return false;
            }
            let s = if cross > 0.0 { 1 } else { -1 };
            if sign == 0 {
                sign = s;
            } else if sign != s {
                return false;
            }
        }
        area2.abs() * 0.5 > 0.03
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProcessOptions {
    pub quad: ScanQuad,
    pub filter: ScanFilterPreset,
    /// Clockwise 90-degree quarter turns (`0..=3`).
    pub rotation_quarter_turns: u8,
    pub flip_horizontal: bool,
    /// Brightness offset in `-0.4..=0.4`.
    pub brightness: f32,
    /// Contrast multiplier in `0.5..=2.0`.
    pub contrast: f32,
    /// Adaptive threshold bias in `-0.25..=0.25`.
    pub bw_threshold_bias: f32,
    pub paper_size: Option<PaperSize>,
    pub jpeg_quality: u8,
    pub output_max_dim: u32,
}

impl Default for ScanProcessOptions {
    fn default() -> Self {
        Self {
            quad: ScanQuad::default_full(),
            filter: ScanFilterPreset::DocumentMagic,
            rotation_quarter_turns: 0,
            flip_horizontal: false,
            brightness: 0.0,
            contrast: 1.0,
            bw_threshold_bias: 0.0,
            paper_size: Some(PaperSize::A4),
            jpeg_quality: 85,
            output_max_dim: 2200,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessedScan {
    pub rgba: RgbaImage,
    pub encoded_bytes: Vec<u8>,
    pub mime: &'static str,
}

/// Solves a 3x3 planar homography mapping `src[i]` -> `dst[i]` for `i in 0..4`.
/// Returns row-major `[h00, h01, h02, h10, h11, h12, h20, h21, 1.0]`.
pub fn solve_homography(src: [[f64; 2]; 4], dst: [[f64; 2]; 4]) -> Option<[f64; 9]> {
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let sx = src[i][0];
        let sy = src[i][1];
        let dx = dst[i][0];
        let dy = dst[i][1];
        let r0 = i * 2;
        let r1 = r0 + 1;
        a[r0] = [sx, sy, 1.0, 0.0, 0.0, 0.0, -dx * sx, -dx * sy, dx];
        a[r1] = [0.0, 0.0, 0.0, sx, sy, 1.0, -dy * sx, -dy * sy, dy];
    }

    // Gaussian elimination with partial pivoting
    for col in 0..8 {
        let mut pivot_row = col;
        let mut max_val = a[col][col].abs();
        for r in (col + 1)..8 {
            let v = a[r][col].abs();
            if v > max_val {
                max_val = v;
                pivot_row = r;
            }
        }
        if max_val < 1e-10 {
            return None;
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
        }
        let piv = a[col][col];
        for c in col..9 {
            a[col][c] /= piv;
        }
        for r in 0..8 {
            if r == col {
                continue;
            }
            let factor = a[r][col];
            if factor.abs() < 1e-15 {
                continue;
            }
            for c in col..9 {
                a[r][c] -= factor * a[col][c];
            }
        }
    }

    Some([
        a[0][8], a[1][8], a[2][8], a[3][8], a[4][8], a[5][8], a[6][8], a[7][8], 1.0,
    ])
}

/// Computes target `(width, height)` in pixels from the quad geometry and optional `PaperSize`.
pub fn target_dimensions_for_quad(
    src_w: u32,
    src_h: u32,
    quad: ScanQuad,
    paper: Option<PaperSize>,
    max_dim: u32,
) -> (u32, u32) {
    let q = quad.clamped().corners;
    let sw = src_w.max(1) as f64;
    let sh = src_h.max(1) as f64;
    let px = |p: [f32; 2]| [p[0] as f64 * sw, p[1] as f64 * sh];
    let tl = px(q[0]);
    let tr = px(q[1]);
    let br = px(q[2]);
    let bl = px(q[3]);

    let dist = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let est_w = dist(tl, tr).max(dist(bl, br)).max(32.0);
    let est_h = dist(tl, bl).max(dist(tr, br)).max(32.0);

    let (mut out_w, mut out_h) = match paper {
        Some(p) => {
            let (pw, ph) = p.dimensions_pt();
            let (tw, th) = if est_w > est_h && pw < ph {
                (ph, pw)
            } else if est_h >= est_w && pw > ph {
                (ph, pw)
            } else {
                (pw, ph)
            };
            let aspect = (tw / th.max(1.0)).clamp(0.25, 4.0);
            if est_w / est_h > aspect {
                (est_w, est_w / aspect)
            } else {
                (est_h * aspect, est_h)
            }
        }
        None => (est_w, est_h),
    };

    let cap = max_dim.max(64) as f64;
    let longest = out_w.max(out_h);
    if longest > cap {
        let scale = cap / longest;
        out_w *= scale;
        out_h *= scale;
    }

    (out_w.round().max(16.0) as u32, out_h.round().max(16.0) as u32)
}

#[inline]
fn cubic_weight(x: f32) -> f32 {
    let ax = x.abs();
    if ax < 1.0 {
        (1.5 * ax - 2.5) * ax * ax + 1.0
    } else if ax < 2.0 {
        ((-0.5 * ax + 2.5) * ax - 4.0) * ax + 2.0
    } else {
        0.0
    }
}

/// Catmull-Rom bicubic inverse-homography perspective warp from `quad` in `src` to `out_w x out_h`.
pub fn warp_perspective(src: &RgbaImage, quad: ScanQuad, out_w: u32, out_h: u32) -> RgbaImage {
    let sw = src.width().max(1);
    let sh = src.height().max(1);
    let ow = out_w.max(1);
    let oh = out_h.max(1);

    let q = quad.clamped().corners;
    let src_pts = [
        [q[0][0] as f64 * (sw - 1) as f64, q[0][1] as f64 * (sh - 1) as f64],
        [q[1][0] as f64 * (sw - 1) as f64, q[1][1] as f64 * (sh - 1) as f64],
        [q[2][0] as f64 * (sw - 1) as f64, q[2][1] as f64 * (sh - 1) as f64],
        [q[3][0] as f64 * (sw - 1) as f64, q[3][1] as f64 * (sh - 1) as f64],
    ];
    let dst_pts = [
        [0.0, 0.0],
        [(ow - 1) as f64, 0.0],
        [(ow - 1) as f64, (oh - 1) as f64],
        [0.0, (oh - 1) as f64],
    ];

    let Some(h) = solve_homography(dst_pts, src_pts) else {
        return image::imageops::resize(src, ow, oh, FilterType::CatmullRom);
    };

    let src_raw = src.as_raw();
    let mut dst_raw = vec![255u8; (ow as usize) * (oh as usize) * 4];
    let max_sx = (sw - 1) as f64;
    let max_sy = (sh - 1) as f64;
    let max_xi = (sw as isize) - 1;
    let max_yi = (sh as isize) - 1;
    let stride = (sw as usize) * 4;

    for y in 0..oh {
        let dy = y as f64;
        let row_off = (y as usize) * (ow as usize) * 4;
        for x in 0..ow {
            let dx = x as f64;
            let denom = h[6] * dx + h[7] * dy + h[8];
            if denom.abs() < 1e-9 {
                continue;
            }
            let sx = ((h[0] * dx + h[1] * dy + h[2]) / denom).clamp(0.0, max_sx);
            let sy = ((h[3] * dx + h[4] * dy + h[5]) / denom).clamp(0.0, max_sy);

            let ix = sx.floor() as isize;
            let iy = sy.floor() as isize;
            let fx = (sx - ix as f64) as f32;
            let fy = (sy - iy as f64) as f32;

            let wx = [
                cubic_weight(fx + 1.0),
                cubic_weight(fx),
                cubic_weight(fx - 1.0),
                cubic_weight(fx - 2.0),
            ];
            let wy = [
                cubic_weight(fy + 1.0),
                cubic_weight(fy),
                cubic_weight(fy - 1.0),
                cubic_weight(fy - 2.0),
            ];

            let mut acc = [0.0f32; 3];
            for (ky, &w_y) in wy.iter().enumerate() {
                let sy_i = (iy + ky as isize - 1).clamp(0, max_yi) as usize;
                let r_off = sy_i * stride;
                for (kx, &w_x) in wx.iter().enumerate() {
                    let sx_i = (ix + kx as isize - 1).clamp(0, max_xi) as usize;
                    let w_tot = w_x * w_y;
                    let pi = r_off + sx_i * 4;
                    acc[0] += src_raw[pi] as f32 * w_tot;
                    acc[1] += src_raw[pi + 1] as f32 * w_tot;
                    acc[2] += src_raw[pi + 2] as f32 * w_tot;
                }
            }

            let out_i = row_off + (x as usize) * 4;
            dst_raw[out_i] = acc[0].round().clamp(0.0, 255.0) as u8;
            dst_raw[out_i + 1] = acc[1].round().clamp(0.0, 255.0) as u8;
            dst_raw[out_i + 2] = acc[2].round().clamp(0.0, 255.0) as u8;
            dst_raw[out_i + 3] = 255;
        }
    }

    RgbaImage::from_raw(ow, oh, dst_raw).unwrap_or_else(|| RgbaImage::new(ow, oh))
}

/// Computes Laplacian edge variance over the central frame region to pick the sharpest capture.
pub fn frame_sharpness_score(src: &RgbaImage) -> f32 {
    let sw = src.width();
    let sh = src.height();
    if sw < 16 || sh < 16 {
        return 0.0;
    }
    let dw = 320u32.min(sw);
    let dh = ((sh as f64 * dw as f64 / sw as f64).round() as u32).clamp(16, 240);
    let luma = downsample_luma_thumb(src, dw, dh);
    let w = dw as usize;
    let h = dh as usize;
    let x0 = (w / 8).max(1);
    let x1 = (w * 7 / 8).min(w - 1);
    let y0 = (h / 8).max(1);
    let y1 = (h * 7 / 8).min(h - 1);
    let mut sum = 0.0f64;
    let mut sum2 = 0.0f64;
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = y * w + x;
            let lap = 4.0 * luma[idx] as f64
                - luma[idx - 1] as f64
                - luma[idx + 1] as f64
                - luma[idx - w] as f64
                - luma[idx + w] as f64;
            sum += lap;
            sum2 += lap * lap;
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    let mean = sum / count as f64;
    (sum2 / count as f64 - mean * mean).max(0.0) as f32
}

/// Smoothly blends `prev` toward `target` for jitter-free live auto-framing.
pub fn smooth_quad(prev: ScanQuad, target: ScanQuad, alpha: f32) -> ScanQuad {
    if prev == ScanQuad::default_full() {
        return target.clamped();
    }
    let a = alpha.clamp(0.05, 1.0);
    let mut out = prev.corners;
    for i in 0..4 {
        out[i][0] = prev.corners[i][0] + (target.corners[i][0] - prev.corners[i][0]) * a;
        out[i][1] = prev.corners[i][1] + (target.corners[i][1] - prev.corners[i][1]) * a;
    }
    ScanQuad { corners: out }.clamped()
}

/// Downsamples an RGBA frame to a compact grayscale buffer for motion scoring.
pub fn downsample_luma_thumb(src: &RgbaImage, w: u32, h: u32) -> Vec<u8> {
    let tw = w.max(4);
    let th = h.max(4);
    let sw = src.width().max(1);
    let sh = src.height().max(1);
    let raw = src.as_raw();
    let mut out = Vec::with_capacity((tw * th) as usize);
    for y in 0..th {
        let sy = ((y as u64 * sh as u64) / th as u64).min(sh as u64 - 1) as usize;
        for x in 0..tw {
            let sx = ((x as u64 * sw as u64) / tw as u64).min(sw as u64 - 1) as usize;
            let idx = (sy * sw as usize + sx) * 4;
            let l = (raw[idx] as u32 * 77 + raw[idx + 1] as u32 * 150 + raw[idx + 2] as u32 * 29) >> 8;
            out.push(l as u8);
        }
    }
    out
}

/// Mean absolute normalized difference in `[0.0..=1.0]` between two same-sized luma thumbnails.
pub fn frame_motion_score(prev: &[u8], curr: &[u8]) -> f32 {
    if prev.is_empty() || prev.len() != curr.len() {
        return 1.0;
    }
    let sum: u64 = prev
        .iter()
        .zip(curr.iter())
        .map(|(&a, &b)| (a as i32 - b as i32).unsigned_abs() as u64)
        .sum();
    (sum as f64 / (prev.len() as f64 * 255.0)) as f32
}

#[derive(Clone, Copy)]
struct HoughLinePeak {
    theta_rad: f32,
    rho: f32,
    votes: f32,
}

fn line_intersection(a: HoughLinePeak, b: HoughLinePeak) -> Option<[f32; 2]> {
    let ca = a.theta_rad.cos();
    let sa = a.theta_rad.sin();
    let cb = b.theta_rad.cos();
    let sb = b.theta_rad.sin();
    let det = ca * sb - sa * cb;
    if det.abs() < 0.15 {
        return None;
    }
    let x = (a.rho * sb - b.rho * sa) / det;
    let y = (ca * b.rho - cb * a.rho) / det;
    if x.is_finite() && y.is_finite() {
        Some([x, y])
    } else {
        None
    }
}

fn quad_angles_ok(c: [[f32; 2]; 4]) -> bool {
    for i in 0..4 {
        let p0 = c[(i + 3) % 4];
        let p1 = c[i];
        let p2 = c[(i + 1) % 4];
        let ux = p0[0] - p1[0];
        let uy = p0[1] - p1[1];
        let vx = p2[0] - p1[0];
        let vy = p2[1] - p1[1];
        let lu = ux.hypot(uy);
        let lv = vx.hypot(vy);
        if lu < 0.08 || lv < 0.08 {
            return false;
        }
        let cos_a = ((ux * vx + uy * vy) / (lu * lv)).clamp(-1.0, 1.0);
        // Interior angle in [50..130] deg
        if cos_a.abs() > 0.65 {
            return false;
        }
    }
    true
}

fn quad_area_norm(c: [[f32; 2]; 4]) -> f32 {
    let mut a = 0.0f32;
    for i in 0..4 {
        let j = (i + 1) % 4;
        a += c[i][0] * c[j][1] - c[j][0] * c[i][1];
    }
    a.abs() * 0.5
}

fn score_quad_candidate(
    quad: ScanQuad,
    rgb: &[[u8; 3]],
    grad: &[f32],
    w: usize,
    h: usize,
    edge_thresh: f32,
) -> f32 {
    let q = quad.clamped().corners;
    if !quad.is_valid_convex() || !quad_angles_ok(q) {
        return -1.0;
    }
    let area = quad_area_norm(q);
    if !(0.10..=0.96).contains(&area) {
        return -1.0;
    }

    let fw = (w - 1).max(1) as f32;
    let fh = (h - 1).max(1) as f32;
    let mut total_support = 0.0f32;
    let mut total_contrast = 0.0f32;
    let mut min_edge_support = 1.0f32;
    let samples_per_edge = 36usize;

    for e in 0..4 {
        let a = [q[e][0] * fw, q[e][1] * fh];
        let b = [q[(e + 1) % 4][0] * fw, q[(e + 1) % 4][1] * fh];
        let ex = b[0] - a[0];
        let ey = b[1] - a[1];
        let elen = ex.hypot(ey).max(1.0);
        // Outward normal for clockwise TL->TR->BR->BL in screen coords (+y down) is (ey, -ex)
        let nx = ey / elen;
        let ny = -ex / elen;

        let mut edge_hits = 0usize;
        let mut edge_contrast_sum = 0.0f32;

        for s in 2..(samples_per_edge - 2) {
            let t = s as f32 / (samples_per_edge - 1) as f32;
            let px = a[0] + ex * t;
            let py = a[1] + ey * t;

            let mut local_max_g = 0.0f32;
            for d in -2..=2isize {
                let sx = (px + nx * d as f32).round() as isize;
                let sy = (py + ny * d as f32).round() as isize;
                if sx >= 0 && sx < w as isize && sy >= 0 && sy < h as isize {
                    local_max_g = local_max_g.max(grad[sy as usize * w + sx as usize]);
                }
            }
            if local_max_g >= edge_thresh {
                edge_hits += 1;
            }

            let ix = (px - nx * 3.0).round().clamp(0.0, fw) as usize;
            let iy = (py - ny * 3.0).round().clamp(0.0, fh) as usize;
            let ox = (px + nx * 3.0).round().clamp(0.0, fw) as usize;
            let oy = (py + ny * 3.0).round().clamp(0.0, fh) as usize;
            let pin = rgb[iy * w + ix];
            let pout = rgb[oy * w + ox];
            let diff = ((pin[0] as i32 - pout[0] as i32).abs()
                + (pin[1] as i32 - pout[1] as i32).abs()
                + (pin[2] as i32 - pout[2] as i32).abs()) as f32
                / (3.0 * 255.0);
            edge_contrast_sum += diff;
        }

        let valid_n = (samples_per_edge - 4) as f32;
        let support = edge_hits as f32 / valid_n;
        min_edge_support = min_edge_support.min(support);
        total_support += support;
        total_contrast += edge_contrast_sum / valid_n;
    }

    let mean_support = total_support * 0.25;
    let mean_contrast = total_contrast * 0.25;
    // Penalize quads missing an entire border edge
    let completeness_bonus = if min_edge_support > 0.25 { 0.18 } else { 0.0 };
    // Strongly favor outer full-poster boundary over inner text/margin boxes when both have clean edges
    let area_bonus = area * 0.65;
    let outer_edge_bonus = if min_edge_support > 0.45 { area * 0.45 } else { 0.0 };
    mean_support * 0.45 + mean_contrast * 0.35 + area_bonus + outer_edge_bonus + completeness_bonus
}

fn detect_hough_quad(rgb: &[[u8; 3]], grad: &[f32], w: usize, h: usize, edge_thresh: f32) -> Option<(ScanQuad, f32)> {
    const N_THETA: usize = 90;
    let diag = ((w * w + h * h) as f32).sqrt().ceil() as usize;
    let rho_bins = diag * 2 + 1;
    let mut acc = vec![0.0f32; N_THETA * rho_bins];

    let mut sin_t = [0.0f32; N_THETA];
    let mut cos_t = [0.0f32; N_THETA];
    for t in 0..N_THETA {
        let rad = (t as f32 * 2.0).to_radians();
        cos_t[t] = rad.cos();
        sin_t[t] = rad.sin();
    }

    // Vote using edge pixels with directional gradient weighting
    for y in 2..(h - 2) {
        for x in 2..(w - 2) {
            let g = grad[y * w + x];
            if g < edge_thresh {
                continue;
            }
            let fx = x as f32;
            let fy = y as f32;
            let wt = (g / edge_thresh).min(4.0);
            for t in 0..N_THETA {
                let rho = fx * cos_t[t] + fy * sin_t[t];
                let r_bin = ((rho + diag as f32).round() as isize).clamp(0, rho_bins as isize - 1) as usize;
                acc[t * rho_bins + r_bin] += wt;
            }
        }
    }

    // Collect non-maximum-suppressed peaks
    let mut peaks: Vec<HoughLinePeak> = Vec::new();
    for t in 0..N_THETA {
        for r in 3..(rho_bins - 3) {
            let v = acc[t * rho_bins + r];
            if v < 18.0 {
                continue;
            }
            let mut is_max = true;
            for dt in -2..=2isize {
                let nt = ((t as isize + dt).rem_euclid(N_THETA as isize)) as usize;
                for dr in -4..=4isize {
                    if dt == 0 && dr == 0 {
                        continue;
                    }
                    let nr = (r as isize + dr) as usize;
                    if nr < rho_bins && acc[nt * rho_bins + nr] > v {
                        is_max = false;
                        break;
                    }
                }
                if !is_max {
                    break;
                }
            }
            if is_max {
                peaks.push(HoughLinePeak {
                    theta_rad: (t as f32 * 2.0).to_radians(),
                    rho: r as f32 - diag as f32,
                    votes: v,
                });
            }
        }
    }
    peaks.sort_by(|a, b| b.votes.partial_cmp(&a.votes).unwrap_or(std::cmp::Ordering::Equal));
    peaks.truncate(40);

    // Split peaks into near-horizontal (theta ~ 90°) and near-vertical (theta ~ 0°/180°),
    // evaluating against center coordinates so outer poster edges are found cleanly.
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let mut tops = Vec::new();
    let mut bots = Vec::new();
    let mut lefts = Vec::new();
    let mut rights = Vec::new();

    for p in &peaks {
        let deg = p.theta_rad.to_degrees();
        let horiz_dist = (deg - 90.0).abs();
        let vert_dist = deg.min(180.0 - deg);
        if horiz_dist <= 32.0 && p.theta_rad.sin().abs() > 0.3 {
            let y_mid = (p.rho - cx * p.theta_rad.cos()) / p.theta_rad.sin();
            if y_mid >= -4.0 && y_mid < cy * 0.92 {
                tops.push((y_mid, *p));
            } else if y_mid > cy * 1.08 && y_mid <= h as f32 + 4.0 {
                bots.push((y_mid, *p));
            }
        } else if vert_dist <= 32.0 && p.theta_rad.cos().abs() > 0.3 {
            let x_mid = (p.rho - cy * p.theta_rad.sin()) / p.theta_rad.cos();
            if x_mid >= -4.0 && x_mid < cx * 0.92 {
                lefts.push((x_mid, *p));
            } else if x_mid > cx * 1.08 && x_mid <= w as f32 + 4.0 {
                rights.push((x_mid, *p));
            }
        }
    }

    // Include both highest-vote lines and outermost strong lines so outer poster borders
    // always compete against inner banner edges.
    let pick_candidates = |mut list: Vec<(f32, HoughLinePeak)>, prefer_min_coord: bool| -> Vec<HoughLinePeak> {
        let mut out: Vec<HoughLinePeak> = list.iter().take(4).map(|x| x.1).collect();
        if prefer_min_coord {
            list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        } else {
            list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        }
        for (_, p) in list.into_iter().take(3) {
            if !out.iter().any(|o| (o.rho - p.rho).abs() < 4.0 && (o.theta_rad - p.theta_rad).abs() < 0.06) {
                out.push(p);
            }
        }
        out.truncate(6);
        out
    };

    let tops = pick_candidates(tops, true);
    let bots = pick_candidates(bots, false);
    let lefts = pick_candidates(lefts, true);
    let rights = pick_candidates(rights, false);

    let fw = (w - 1).max(1) as f32;
    let fh = (h - 1).max(1) as f32;
    let mut best: Option<(ScanQuad, f32)> = None;

    for &top in &tops {
        for &bot in &bots {
            for &left in &lefts {
                for &right in &rights {
                    let (Some(tl), Some(tr), Some(br), Some(bl)) = (
                        line_intersection(top, left),
                        line_intersection(top, right),
                        line_intersection(bot, right),
                        line_intersection(bot, left),
                    ) else {
                        continue;
                    };
                    let cand = ScanQuad {
                        corners: [
                            [tl[0] / fw, tl[1] / fh],
                            [tr[0] / fw, tr[1] / fh],
                            [br[0] / fw, br[1] / fh],
                            [bl[0] / fw, bl[1] / fh],
                        ],
                    };
                    // Reject corners pushed far outside frame
                    if cand
                        .corners
                        .iter()
                        .any(|c| c[0] < -0.06 || c[0] > 1.06 || c[1] < -0.06 || c[1] > 1.06)
                    {
                        continue;
                    }
                    let sc = score_quad_candidate(cand, rgb, grad, w, h, edge_thresh);
                    if best.as_ref().is_none_or(|(_, bs)| sc > *bs) {
                        best = Some((cand.clamped(), sc));
                    }
                }
            }
        }
    }

    best
}

fn detect_otsu_quad(luma: &[u8], w: usize, h: usize) -> Option<ScanQuad> {
    let n = luma.len();
    let mut hist = [0u64; 256];
    for &v in luma {
        hist[v as usize] += 1;
    }
    let total = n as f64;
    let total_sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &c)| i as f64 * c as f64)
        .sum();
    let mut w_bg = 0.0f64;
    let mut sum_bg = 0.0f64;
    let mut best_var = -1.0f64;
    let mut thresh = 128u8;
    for (t, &c) in hist.iter().enumerate() {
        w_bg += c as f64;
        if w_bg <= 0.0 {
            continue;
        }
        let w_fg = total - w_bg;
        if w_fg <= 0.0 {
            break;
        }
        sum_bg += t as f64 * c as f64;
        let m_bg = sum_bg / w_bg;
        let m_fg = (total_sum - sum_bg) / w_fg;
        let var = w_bg * w_fg * (m_bg - m_fg) * (m_bg - m_fg);
        if var > best_var {
            best_var = var;
            thresh = t as u8;
        }
    }

    let between_var = best_var / (total * total);
    if between_var < 120.0 {
        return None;
    }
    let thresh = thresh.saturating_add(1);

    let mask: Vec<bool> = luma.iter().map(|&v| v >= thresh).collect();
    let mut visited = vec![false; n];
    let mut best_comp: Vec<(usize, usize)> = Vec::new();
    let mut queue: Vec<usize> = Vec::with_capacity(2048);

    for start in 0..n {
        if !mask[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        queue.clear();
        queue.push(start);
        let mut comp: Vec<(usize, usize)> = Vec::new();
        let mut head = 0usize;
        while head < queue.len() {
            let idx = queue[head];
            head += 1;
            let x = idx % w;
            let y = idx / w;
            comp.push((x, y));

            if x > 0 {
                let nb = idx - 1;
                if mask[nb] && !visited[nb] {
                    visited[nb] = true;
                    queue.push(nb);
                }
            }
            if x + 1 < w {
                let nb = idx + 1;
                if mask[nb] && !visited[nb] {
                    visited[nb] = true;
                    queue.push(nb);
                }
            }
            if y > 0 {
                let nb = idx - w;
                if mask[nb] && !visited[nb] {
                    visited[nb] = true;
                    queue.push(nb);
                }
            }
            if y + 1 < h {
                let nb = idx + w;
                if mask[nb] && !visited[nb] {
                    visited[nb] = true;
                    queue.push(nb);
                }
            }
        }
        if comp.len() > best_comp.len() {
            best_comp = comp;
        }
    }

    let area_ratio = best_comp.len() as f64 / total;
    if !(0.08..=0.96).contains(&area_ratio) {
        return None;
    }

    let mut tl = (0isize, 0isize);
    let mut tr = (0isize, 0isize);
    let mut br = (0isize, 0isize);
    let mut bl = (0isize, 0isize);
    let mut min_sum = isize::MAX;
    let mut max_sum = isize::MIN;
    let mut max_diff = isize::MIN;
    let mut min_diff = isize::MAX;

    for &(ux, uy) in &best_comp {
        let x = ux as isize;
        let y = uy as isize;
        let sum = x + y;
        let diff = x - y;
        if sum < min_sum {
            min_sum = sum;
            tl = (x, y);
        }
        if sum > max_sum {
            max_sum = sum;
            br = (x, y);
        }
        if diff > max_diff {
            max_diff = diff;
            tr = (x, y);
        }
        if diff < min_diff {
            min_diff = diff;
            bl = (x, y);
        }
    }

    let norm = |p: (isize, isize)| {
        [
            (p.0 as f32 / (w - 1).max(1) as f32).clamp(0.0, 1.0),
            (p.1 as f32 / (h - 1).max(1) as f32).clamp(0.0, 1.0),
        ]
    };
    let quad = ScanQuad {
        corners: [norm(tl), norm(tr), norm(br), norm(bl)],
    }
    .clamped();
    if quad.is_valid_convex() {
        Some(quad)
    } else {
        None
    }
}

/// Detects the document quadrilateral in `src` using a hybrid multi-channel Sobel Hough
/// 4-line detector (handles colorful & dark-bordered posters) and an Otsu bright-sheet
/// detector, picking the highest-scoring border candidate.
pub fn detect_document_quad(src: &RgbaImage) -> Option<ScanQuad> {
    let sw = src.width();
    let sh = src.height();
    if sw < 24 || sh < 24 {
        return None;
    }
    let dw = 280u32.min(sw);
    let dh = ((sh as f64 * dw as f64 / sw as f64).round() as u32).clamp(24, 240);
    let w = dw as usize;
    let h = dh as usize;
    let raw = src.as_raw();

    let mut rgb = Vec::with_capacity(w * h);
    let mut luma = Vec::with_capacity(w * h);
    for y in 0..dh {
        let sy = ((y as u64 * sh as u64) / dh as u64).min(sh as u64 - 1) as usize;
        for x in 0..dw {
            let sx = ((x as u64 * sw as u64) / dw as u64).min(sw as u64 - 1) as usize;
            let idx = (sy * sw as usize + sx) * 4;
            let r = raw[idx];
            let g = raw[idx + 1];
            let b = raw[idx + 2];
            rgb.push([r, g, b]);
            luma.push(((r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8) as u8);
        }
    }

    // Per-channel Sobel gradient magnitude
    let mut grad = vec![0.0f32; w * h];
    let mut grad_vals = Vec::with_capacity(w * h);
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let mut max_g = 0.0f32;
            for c in 0..3 {
                let p = |yy: usize, xx: usize| rgb[yy * w + xx][c] as f32;
                let gx = -p(y - 1, x - 1) + p(y - 1, x + 1)
                    - 2.0 * p(y, x - 1)
                    + 2.0 * p(y, x + 1)
                    - p(y + 1, x - 1)
                    + p(y + 1, x + 1);
                let gy = -p(y - 1, x - 1) - 2.0 * p(y - 1, x) - p(y - 1, x + 1)
                    + p(y + 1, x - 1)
                    + 2.0 * p(y + 1, x)
                    + p(y + 1, x + 1);
                max_g = max_g.max(gx.hypot(gy));
            }
            grad[y * w + x] = max_g;
            grad_vals.push(max_g);
        }
    }
    grad_vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p90 = grad_vals
        .get((grad_vals.len() * 88) / 100)
        .copied()
        .unwrap_or(45.0);
    let edge_thresh = p90.min(180.0).max(40.0);

    let hough_cand = detect_hough_quad(&rgb, &grad, w, h, edge_thresh);
    let otsu_cand = detect_otsu_quad(&luma, w, h)
        .map(|q| (q, score_quad_candidate(q, &rgb, &grad, w, h, edge_thresh)));

    let winner = match (hough_cand, otsu_cand) {
        (Some((hq, hs)), Some((oq, os))) => {
            if hs >= os {
                (hq, hs)
            } else {
                (oq, os)
            }
        }
        (Some(h_res), None) => h_res,
        (None, Some(o_res)) => o_res,
        (None, None) => return None,
    };

    if winner.1 >= 0.40 {
        Some(winner.0)
    } else {
        None
    }
}

fn build_integral(w: usize, h: usize, sample: impl Fn(usize) -> u64) -> Vec<u64> {
    let stride = w + 1;
    let mut sat = vec![0u64; stride * (h + 1)];
    for y in 0..h {
        let mut row_acc = 0u64;
        for x in 0..w {
            row_acc += sample(y * w + x);
            sat[(y + 1) * stride + (x + 1)] = sat[y * stride + (x + 1)] + row_acc;
        }
    }
    sat
}

#[inline]
fn sat_box_mean(sat: &[u64], stride: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> f32 {
    let sum = sat[y1 * stride + x1] + sat[y0 * stride + x0]
        - sat[y0 * stride + x1]
        - sat[y1 * stride + x0];
    let area = ((x1 - x0) * (y1 - y0)).max(1) as f32;
    sum as f32 / area
}

/// Averages up to 6 same-sized frames per channel to suppress indoor webcam ISO noise.
pub fn average_aligned_frames(frames: &[RgbaImage]) -> Option<RgbaImage> {
    let first = frames.first()?;
    let (w, h) = first.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let matching: Vec<&RgbaImage> = frames
        .iter()
        .filter(|f| f.dimensions() == (w, h))
        .take(6)
        .collect();
    if matching.is_empty() {
        return None;
    }
    if matching.len() == 1 {
        return Some(matching[0].clone());
    }
    let count = matching.len() as u32;
    let half = count / 2;
    let n_px = (w as usize) * (h as usize);
    let mut acc = vec![0u32; n_px * 3];
    for frame in matching {
        let raw = frame.as_raw();
        for (i, px) in raw.chunks_exact(4).enumerate() {
            let b = i * 3;
            acc[b] += px[0] as u32;
            acc[b + 1] += px[1] as u32;
            acc[b + 2] += px[2] as u32;
        }
    }
    let mut out = vec![255u8; n_px * 4];
    for i in 0..n_px {
        let b = i * 3;
        let o = i * 4;
        out[o] = ((acc[b] + half) / count).min(255) as u8;
        out[o + 1] = ((acc[b + 1] + half) / count).min(255) as u8;
        out[o + 2] = ((acc[b + 2] + half) / count).min(255) as u8;
        out[o + 3] = 255;
    }
    RgbaImage::from_raw(w, h, out)
}

#[inline]
fn adjust_bc(val: f32, brightness: f32, contrast: f32) -> u8 {
    let centered = (val / 255.0 - 0.5) * contrast + 0.5 + brightness;
    (centered * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Fast 3x3 edge-preserving bilateral filter that cleans flat paper grain while keeping text sharp.
fn edge_preserving_denoise(img: &RgbaImage, sigma_r: f32) -> RgbaImage {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w < 3 || h < 3 {
        return img.clone();
    }
    let src = img.as_raw();
    let mut dst = src.to_vec();
    let inv_sig2 = 1.0 / (sigma_r * sigma_r).max(1.0);
    let spatial = [1.0f32, 2.0, 1.0, 2.0, 4.0, 2.0, 1.0, 2.0, 1.0];

    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y2 = (y + 1).min(h - 1);
        let ys = [y0, y, y2];
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x2 = (x + 1).min(w - 1);
            let xs = [x0, x, x2];
            let ci = (y * w + x) * 4;
            let cr = src[ci] as f32;
            let cg = src[ci + 1] as f32;
            let cb = src[ci + 2] as f32;
            let clum = 0.299 * cr + 0.587 * cg + 0.114 * cb;

            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut sum_w = 0.0f32;

            for ky in 0..3 {
                let ny = ys[ky];
                for kx in 0..3 {
                    let nx = xs[kx];
                    let ni = (ny * w + nx) * 4;
                    let nr = src[ni] as f32;
                    let ng = src[ni + 1] as f32;
                    let nb = src[ni + 2] as f32;
                    let nlum = 0.299 * nr + 0.587 * ng + 0.114 * nb;
                    let dl = nlum - clum;
                    let dr = nr - cr;
                    let dg = ng - cg;
                    let db = nb - cb;
                    let diff2 = dl * dl * 0.65 + (dr * dr + dg * dg + db * db) * 0.18;
                    let rw = 1.0 / (1.0 + diff2 * inv_sig2);
                    let w_tot = spatial[ky * 3 + kx] * rw;
                    sum_r += nr * w_tot;
                    sum_g += ng * w_tot;
                    sum_b += nb * w_tot;
                    sum_w += w_tot;
                }
            }

            let inv = 1.0 / sum_w.max(1e-5);
            dst[ci] = (sum_r * inv).round().clamp(0.0, 255.0) as u8;
            dst[ci + 1] = (sum_g * inv).round().clamp(0.0, 255.0) as u8;
            dst[ci + 2] = (sum_b * inv).round().clamp(0.0, 255.0) as u8;
            dst[ci + 3] = 255;
        }
    }

    RgbaImage::from_raw(img.width(), img.height(), dst).unwrap_or_else(|| img.clone())
}

/// Estimates uneven paper illumination as a scalar luminance map (zero color cast!)
/// plus a tightly clamped neutral white-balance gain `[wb_r, wb_g, wb_b]`.
fn estimate_luma_background(img: &RgbaImage) -> (usize, usize, Vec<f32>, [f32; 3]) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let gw = (w / 4).clamp(48, 260).min(w.max(1));
    let gh = ((h * gw / w.max(1)).max(48)).min(260).min(h.max(1));
    let raw = img.as_raw();

    let mut grid = vec![0.0f32; gw * gh];
    let mut neutral_r = 0.0f64;
    let mut neutral_g = 0.0f64;
    let mut neutral_b = 0.0f64;
    let mut neutral_cnt = 0u64;

    for gy in 0..gh {
        let y0 = gy * h / gh;
        let y1 = ((gy + 1) * h / gh).max(y0 + 1).min(h);
        for gx in 0..gw {
            let x0 = gx * w / gw;
            let x1 = ((gx + 1) * w / gw).max(x0 + 1).min(w);
            let mut max_lum = 0.0f32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = (y * w + x) * 4;
                    let r = raw[idx];
                    let g = raw[idx + 1];
                    let b = raw[idx + 2];
                    let l = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
                    if l > max_lum {
                        max_lum = l;
                    }
                    let mx = r.max(g).max(b);
                    let mn = r.min(g).min(b);
                    if l > 155.0 && mx.saturating_sub(mn) < 22 {
                        neutral_r += r as f64;
                        neutral_g += g as f64;
                        neutral_b += b as f64;
                        neutral_cnt += 1;
                    }
                }
            }
            grid[gy * gw + gx] = max_lum.max(24.0);
        }
    }

    let wb = if neutral_cnt >= 24 {
        let mr = neutral_r / neutral_cnt as f64;
        let mg = neutral_g / neutral_cnt as f64;
        let mb = neutral_b / neutral_cnt as f64;
        let avg = ((mr + mg + mb) / 3.0).max(24.0);
        [
            (avg / mr.max(24.0)).clamp(0.90, 1.10) as f32,
            (avg / mg.max(24.0)).clamp(0.90, 1.10) as f32,
            (avg / mb.max(24.0)).clamp(0.90, 1.10) as f32,
        ]
    } else {
        [1.0, 1.0, 1.0]
    };

    // Separable morphological dilation on scalar luma
    let r_dil = (gw.max(gh) / 24).clamp(3, 12);
    let mut temp = vec![0.0f32; gw * gh];
    for y in 0..gh {
        for x in 0..gw {
            let x0 = x.saturating_sub(r_dil);
            let x1 = (x + r_dil + 1).min(gw);
            let mut mx = 0.0f32;
            for nx in x0..x1 {
                mx = mx.max(grid[y * gw + nx]);
            }
            temp[y * gw + x] = mx;
        }
    }
    for y in 0..gh {
        let y0 = y.saturating_sub(r_dil);
        let y1 = (y + r_dil + 1).min(gh);
        for x in 0..gw {
            let mut mx = 0.0f32;
            for ny in y0..y1 {
                mx = mx.max(temp[ny * gw + x]);
            }
            grid[y * gw + x] = mx;
        }
    }

    // Two separable box-blur passes
    let r_blur = (gw.max(gh) / 18).clamp(4, 14);
    for _ in 0..2 {
        for y in 0..gh {
            for x in 0..gw {
                let x0 = x.saturating_sub(r_blur);
                let x1 = (x + r_blur + 1).min(gw);
                let cnt = (x1 - x0) as f32;
                let mut acc = 0.0f32;
                for nx in x0..x1 {
                    acc += grid[y * gw + nx];
                }
                temp[y * gw + x] = acc / cnt;
            }
        }
        for y in 0..gh {
            let y0 = y.saturating_sub(r_blur);
            let y1 = (y + r_blur + 1).min(gh);
            let cnt = (y1 - y0) as f32;
            for x in 0..gw {
                let mut acc = 0.0f32;
                for ny in y0..y1 {
                    acc += temp[ny * gw + x];
                }
                grid[y * gw + x] = acc / cnt;
            }
        }
    }

    (gw, gh, grid, wb)
}

#[inline]
fn sample_luma_bg_bilinear(
    bg: &[f32],
    gw: usize,
    gh: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> f32 {
    let gx = (x as f32 / (w.saturating_sub(1)).max(1) as f32) * (gw.saturating_sub(1)) as f32;
    let gy = (y as f32 / (h.saturating_sub(1)).max(1) as f32) * (gh.saturating_sub(1)) as f32;
    let x0 = (gx.floor() as usize).min(gw - 1);
    let y0 = (gy.floor() as usize).min(gh - 1);
    let x1 = (x0 + 1).min(gw - 1);
    let y1 = (y0 + 1).min(gh - 1);
    let fx = gx - x0 as f32;
    let fy = gy - y0 as f32;
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    bg[y0 * gw + x0] * w00
        + bg[y0 * gw + x1] * w10
        + bg[y1 * gw + x0] * w01
        + bg[y1 * gw + x1] * w11
}

/// 2-scale clarity + halo-clamped sharpening on ink & midtones (bleached paper stays 255).
fn apply_clarity_and_unsharp(img: &mut RgbaImage, clarity_strength: f32, sharp_amount: f32) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w < 5 || h < 5 {
        return;
    }

    // 1. Mid-radius local contrast clarity via integral luma
    if clarity_strength > 0.01 {
        let src = img.as_raw().to_vec();
        let radius = (w.max(h) / 45).clamp(4, 14);
        let stride = w + 1;
        let sat_l = build_integral(w, h, |i| {
            let b = i * 4;
            (src[b] as u64 * 77 + src[b + 1] as u64 * 150 + src[b + 2] as u64 * 29) >> 8
        });
        let dst = img.as_mut();
        for y in 0..h {
            let y0 = y.saturating_sub(radius);
            let y1 = (y + radius + 1).min(h);
            for x in 0..w {
                let ci = (y * w + x) * 4;
                let lum = 0.299 * src[ci] as f32
                    + 0.587 * src[ci + 1] as f32
                    + 0.114 * src[ci + 2] as f32;
                if lum >= 242.0 {
                    continue;
                }
                let x0 = x.saturating_sub(radius);
                let x1 = (x + radius + 1).min(w);
                let mean = sat_box_mean(&sat_l, stride, x0, y0, x1, y1);
                let mask = ((242.0 - lum) / 24.0).clamp(0.0, 1.0);
                let delta = ((lum - mean) * clarity_strength * mask).clamp(-22.0, 22.0);
                for c in 0..3 {
                    dst[ci + c] = (src[ci + c] as f32 + delta).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    // 2. Halo-clamped 3x3 unsharp mask
    if sharp_amount > 0.01 {
        let src = img.as_raw().to_vec();
        let dst = img.as_mut();
        for y in 1..(h - 1) {
            for x in 1..(w - 1) {
                let ci = (y * w + x) * 4;
                let orig_lum = 0.299 * src[ci] as f32
                    + 0.587 * src[ci + 1] as f32
                    + 0.114 * src[ci + 2] as f32;
                if orig_lum >= 242.0 {
                    continue;
                }
                let mask_weight = ((242.0 - orig_lum) / 22.0).clamp(0.0, 1.0);
                let blur_lum = |row_off: isize, col_off: isize| -> f32 {
                    let ni = ((y as isize + row_off) as usize * w + (x as isize + col_off) as usize) * 4;
                    0.299 * src[ni] as f32 + 0.587 * src[ni + 1] as f32 + 0.114 * src[ni + 2] as f32
                };
                let blurred = (blur_lum(-1, -1)
                    + 2.0 * blur_lum(-1, 0)
                    + blur_lum(-1, 1)
                    + 2.0 * blur_lum(0, -1)
                    + 4.0 * orig_lum
                    + 2.0 * blur_lum(0, 1)
                    + blur_lum(1, -1)
                    + 2.0 * blur_lum(1, 0)
                    + blur_lum(1, 1))
                    / 16.0;
                let delta = ((orig_lum - blurred) * sharp_amount * mask_weight).clamp(-36.0, 36.0);
                for c in 0..3 {
                    dst[ci + c] = (src[ci + c] as f32 + delta).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Removes isolated 1px salt-and-pepper noise dots in blank regions.
fn despeckle_binary_mask(mask: &mut [u8], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let orig = mask.to_vec();
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let idx = y * w + x;
            if orig[idx] == 0 {
                let mut white_neighbors = 0u8;
                for dy in -1..=1isize {
                    for dx in -1..=1isize {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let ni = (y as isize + dy) as usize * w + (x as isize + dx) as usize;
                        if orig[ni] > 128 {
                            white_neighbors += 1;
                        }
                    }
                }
                if white_neighbors >= 7 {
                    mask[idx] = 255;
                }
            }
        }
    }
}

/// Applies the selected document enhancement filter in-place.
pub fn apply_scan_filter(img: &mut RgbaImage, opts: &ScanProcessOptions) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return;
    }
    let brightness = opts.brightness.clamp(-0.4, 0.4);
    let contrast = opts.contrast.clamp(0.5, 2.0);

    match opts.filter {
        ScanFilterPreset::Original => {
            if brightness.abs() < 1e-4 && (contrast - 1.0).abs() < 1e-4 {
                return;
            }
            for px in img.as_mut().chunks_exact_mut(4) {
                px[0] = adjust_bc(px[0] as f32, brightness, contrast);
                px[1] = adjust_bc(px[1] as f32, brightness, contrast);
                px[2] = adjust_bc(px[2] as f32, brightness, contrast);
                px[3] = 255;
            }
        }
        ScanFilterPreset::Lighten => {
            let denoised = edge_preserving_denoise(img, 14.0);
            let (gw, gh, bg, wb) = estimate_luma_background(&denoised);
            let src = denoised.as_raw();
            let dst = img.as_mut();

            for y in 0..h {
                for x in 0..w {
                    let idx = (y * w + x) * 4;
                    let b = sample_luma_bg_bilinear(&bg, gw, gh, x, y, w, h).max(24.0);
                    for c in 0..3 {
                        let orig = (src[idx + c] as f32 / 255.0).clamp(0.0, 1.0);
                        let norm = (src[idx + c] as f32 * wb[c] / b).clamp(0.0, 1.15);
                        let lifted = orig.powf(0.80);
                        let mut v = norm * 0.65 + lifted * 0.35;
                        if v > 0.90 {
                            let t = ((v - 0.90) / 0.12).clamp(0.0, 1.0);
                            v = v + (1.0 - v) * t;
                        }
                        dst[idx + c] = adjust_bc((v * 255.0).clamp(0.0, 255.0), brightness, contrast);
                    }
                    dst[idx + 3] = 255;
                }
            }
            apply_clarity_and_unsharp(img, 0.12, 0.45);
        }
        ScanFilterPreset::DocumentMagic => {
            let denoised = edge_preserving_denoise(img, 12.0);
            let (gw, gh, bg, wb) = estimate_luma_background(&denoised);
            let src = denoised.as_raw();
            let dst = img.as_mut();

            let wp = (0.87 - brightness * 0.25).clamp(0.72, 0.96);
            let bp = (0.14 + (contrast - 1.0) * 0.12).clamp(0.03, 0.36);
            let span = (wp - bp).max(0.15);

            for y in 0..h {
                for x in 0..w {
                    let idx = (y * w + x) * 4;
                    let b = sample_luma_bg_bilinear(&bg, gw, gh, x, y, w, h).max(24.0);
                    let nr = (src[idx] as f32 * wb[0] / b).clamp(0.0, 1.25);
                    let ng = (src[idx + 1] as f32 * wb[1] / b).clamp(0.0, 1.25);
                    let nb = (src[idx + 2] as f32 * wb[2] / b).clamp(0.0, 1.25);

                    let lum = 0.299 * nr + 0.587 * ng + 0.114 * nb;
                    let max_c = nr.max(ng).max(nb);
                    let min_c = nr.min(ng).min(nb);
                    let sat = max_c - min_c;

                    if lum >= wp && sat < 0.12 {
                        dst[idx] = 255;
                        dst[idx + 1] = 255;
                        dst[idx + 2] = 255;
                        dst[idx + 3] = 255;
                        continue;
                    }

                    let remap = |v: f32| -> f32 {
                        let t = ((v - bp) / span).clamp(0.0, 1.0);
                        let s = if t > 0.88 {
                            let f = (t - 0.88) / 0.12;
                            t + (1.0 - t) * f
                        } else {
                            t.powf(1.0 + (contrast - 1.0) * 0.45)
                        };
                        s.clamp(0.0, 1.0)
                    };

                    let mut rr = remap(nr);
                    let mut rg = remap(ng);
                    let mut rb = remap(nb);
                    let rl = 0.299 * rr + 0.587 * rg + 0.114 * rb;

                    if sat < 0.08 {
                        let desat = (1.0 - sat / 0.08).clamp(0.0, 1.0) * 0.65;
                        rr += (rl - rr) * desat;
                        rg += (rl - rg) * desat;
                        rb += (rl - rb) * desat;
                    } else if sat >= 0.12 && lum < wp {
                        let boost = 1.22f32;
                        rr = (rl + (rr - rl) * boost).clamp(0.0, 1.0);
                        rg = (rl + (rg - rl) * boost).clamp(0.0, 1.0);
                        rb = (rl + (rb - rl) * boost).clamp(0.0, 1.0);
                    }

                    dst[idx] = (rr * 255.0).round().clamp(0.0, 255.0) as u8;
                    dst[idx + 1] = (rg * 255.0).round().clamp(0.0, 255.0) as u8;
                    dst[idx + 2] = (rb * 255.0).round().clamp(0.0, 255.0) as u8;
                    dst[idx + 3] = 255;
                }
            }

            apply_clarity_and_unsharp(img, 0.22, 0.80);
        }
        ScanFilterPreset::BlackAndWhite => {
            let denoised = edge_preserving_denoise(img, 18.0);
            let (gw, gh, bg, _) = estimate_luma_background(&denoised);
            let src = denoised.as_raw();
            let n = w * h;
            let mut norm_luma = vec![0.0f32; n];

            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let idx = i * 4;
                    let b = sample_luma_bg_bilinear(&bg, gw, gh, x, y, w, h).max(24.0);
                    let lum = 0.299 * src[idx] as f32
                        + 0.587 * src[idx + 1] as f32
                        + 0.114 * src[idx + 2] as f32;
                    norm_luma[i] = (lum / b * 255.0).clamp(0.0, 255.0);
                }
            }

            let stride = w + 1;
            let sat_l = build_integral(w, h, |i| norm_luma[i].round() as u64);
            let sat_l2 = build_integral(w, h, |i| {
                let v = norm_luma[i].round() as u64;
                v * v
            });

            let radius = (w.max(h) / 22).clamp(12, 42);
            let k = (0.26 + opts.bw_threshold_bias - brightness * 0.30).clamp(0.06, 0.60);
            let paper_floor = (218.0 - brightness * 60.0).clamp(170.0, 245.0);
            let mut mask = vec![255u8; n];

            for y in 0..h {
                let y0 = y.saturating_sub(radius);
                let y1 = (y + radius + 1).min(h);
                for x in 0..w {
                    let x0 = x.saturating_sub(radius);
                    let x1 = (x + radius + 1).min(w);
                    let mean = sat_box_mean(&sat_l, stride, x0, y0, x1, y1);
                    let mean2 = sat_box_mean(&sat_l2, stride, x0, y0, x1, y1);
                    let std = (mean2 - mean * mean).max(0.0).sqrt();
                    let t_sauvola = mean * (1.0 + k * (std / 128.0 - 1.0));
                    let i = y * w + x;
                    let lum = norm_luma[i];
                    if lum < t_sauvola && lum < paper_floor {
                        mask[i] = 0;
                    }
                }
            }

            despeckle_binary_mask(&mut mask, w, h);
            let dst = img.as_mut();
            for (i, &v) in mask.iter().enumerate() {
                let idx = i * 4;
                dst[idx] = v;
                dst[idx + 1] = v;
                dst[idx + 2] = v;
                dst[idx + 3] = 255;
            }
        }
        ScanFilterPreset::Grayscale => {
            let denoised = edge_preserving_denoise(img, 14.0);
            let (gw, gh, bg, _) = estimate_luma_background(&denoised);
            let src = denoised.as_raw();
            let dst = img.as_mut();

            let wp = (0.87 - brightness * 0.25).clamp(0.70, 0.96);
            let bp = (0.16 + (contrast - 1.0) * 0.12).clamp(0.03, 0.40);
            let span = (wp - bp).max(0.15);

            for y in 0..h {
                for x in 0..w {
                    let idx = (y * w + x) * 4;
                    let bg_lum = sample_luma_bg_bilinear(&bg, gw, gh, x, y, w, h).max(24.0);
                    let px_lum = 0.299 * src[idx] as f32
                        + 0.587 * src[idx + 1] as f32
                        + 0.114 * src[idx + 2] as f32;
                    let norm = (px_lum / bg_lum).clamp(0.0, 1.2);
                    let remapped = ((norm - bp) / span).clamp(0.0, 1.0);
                    let v = adjust_bc(remapped * 255.0, 0.0, contrast);
                    dst[idx] = v;
                    dst[idx + 1] = v;
                    dst[idx + 2] = v;
                    dst[idx + 3] = 255;
                }
            }

            apply_clarity_and_unsharp(img, 0.14, 0.50);
        }
    }
}

/// Returns orientation-matched `PaperSize` so landscape scans map onto landscape PDF pages cleanly.
pub fn effective_paper_for_image(
    paper: Option<PaperSize>,
    width_px: u32,
    height_px: u32,
) -> Option<PaperSize> {
    let p = paper?;
    let (pw, ph) = p.dimensions_pt();
    if width_px > height_px && pw < ph {
        Some(PaperSize::Custom {
            width_pt: ph,
            height_pt: pw,
        })
    } else if height_px >= width_px && pw > ph {
        Some(PaperSize::Custom {
            width_pt: ph,
            height_pt: pw,
        })
    } else {
        Some(p)
    }
}

/// Runs the full scan pipeline (flip -> perspective warp -> 90° rotate -> filter -> encode).
pub fn process_scan_frame(src: &RgbaImage, opts: &ScanProcessOptions) -> Result<ProcessedScan> {
    if src.width() == 0 || src.height() == 0 {
        return Err(CoreError::Operation("empty scan frame".into()));
    }

    let flipped;
    let base: &RgbaImage = if opts.flip_horizontal {
        flipped = flip_horizontal(src);
        &flipped
    } else {
        src
    };

    let (tw, th) = target_dimensions_for_quad(
        base.width(),
        base.height(),
        opts.quad,
        opts.paper_size,
        opts.output_max_dim,
    );
    let mut warped = warp_perspective(base, opts.quad, tw, th);

    warped = match opts.rotation_quarter_turns % 4 {
        1 => rotate90(&warped),
        2 => rotate180(&warped),
        3 => rotate270(&warped),
        _ => warped,
    };

    apply_scan_filter(&mut warped, opts);

    let (encoded_bytes, mime) = encode_processed_scan(&warped, opts)?;
    Ok(ProcessedScan {
        rgba: warped,
        encoded_bytes,
        mime,
    })
}

fn encode_processed_scan(img: &RgbaImage, opts: &ScanProcessOptions) -> Result<(Vec<u8>, &'static str)> {
    let mut out = Cursor::new(Vec::new());
    match opts.filter {
        ScanFilterPreset::BlackAndWhite => {
            let luma = DynamicImage::ImageRgba8(img.clone()).to_luma8();
            let enc = PngEncoder::new(&mut out);
            enc.write_image(luma.as_raw(), luma.width(), luma.height(), ColorType::L8.into())
                .map_err(|e| CoreError::Operation(format!("PNG encode failed: {e}")))?;
            Ok((out.into_inner(), "image/png"))
        }
        ScanFilterPreset::Grayscale => {
            let luma = DynamicImage::ImageRgba8(img.clone()).to_luma8();
            let enc = JpegEncoder::new_with_quality(&mut out, opts.jpeg_quality.clamp(40, 98));
            enc.write_image(luma.as_raw(), luma.width(), luma.height(), ColorType::L8.into())
                .map_err(|e| CoreError::Operation(format!("JPEG encode failed: {e}")))?;
            Ok((out.into_inner(), "image/jpeg"))
        }
        ScanFilterPreset::Original | ScanFilterPreset::Lighten | ScanFilterPreset::DocumentMagic => {
            let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            let enc = JpegEncoder::new_with_quality(&mut out, opts.jpeg_quality.clamp(40, 98));
            enc.write_image(rgb.as_raw(), rgb.width(), rgb.height(), ColorType::Rgb8.into())
                .map_err(|e| CoreError::Operation(format!("JPEG encode failed: {e}")))?;
            Ok((out.into_inner(), "image/jpeg"))
        }
    }
}

/// Fast preview render scaled down to `max_preview_dim` so live UI adjustment stays responsive.
pub fn render_scan_preview(src: &RgbaImage, opts: &ScanProcessOptions, max_preview_dim: u32) -> RgbaImage {
    let mut preview_opts = opts.clone();
    preview_opts.output_max_dim = max_preview_dim.clamp(120, 1440);

    let flipped;
    let base: &RgbaImage = if preview_opts.flip_horizontal {
        flipped = flip_horizontal(src);
        &flipped
    } else {
        src
    };

    let (tw, th) = target_dimensions_for_quad(
        base.width(),
        base.height(),
        preview_opts.quad,
        preview_opts.paper_size,
        preview_opts.output_max_dim,
    );
    let mut warped = warp_perspective(base, preview_opts.quad, tw, th);
    warped = match preview_opts.rotation_quarter_turns % 4 {
        1 => rotate90(&warped),
        2 => rotate180(&warped),
        3 => rotate270(&warped),
        _ => warped,
    };
    apply_scan_filter(&mut warped, &preview_opts);
    warped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::images::insert_images_as_pages;
    use lopdf::{Dictionary, Document, Object};

    use image::Rgba;

    fn make_synthetic_sheet(w: u32, h: u32) -> RgbaImage {
        // Dark desk background with a bright tilted white sheet containing a dark bar
        let mut img = RgbaImage::from_pixel(w, h, Rgba([28, 30, 35, 255]));
        for y in (h / 6)..(h * 5 / 6) {
            let x_skew = ((y as i32 - (h as i32 / 2)) / 10).clamp(-15, 15);
            let x_start = (w as i32 / 5 + x_skew).max(0) as u32;
            let x_end = (w as i32 * 4 / 5 + x_skew).min(w as i32) as u32;
            for x in x_start..x_end {
                let is_text = y > h * 2 / 5 && y < h * 2 / 5 + 10 && x > x_start + 15 && x < x_end - 15;
                let px = if is_text {
                    Rgba([20, 20, 22, 255])
                } else {
                    Rgba([238, 240, 242, 255])
                };
                img.put_pixel(x, y, px);
            }
        }
        img
    }

    #[test]
    fn homography_and_warp_rectify_skewed_region() {
        let img = make_synthetic_sheet(320, 240);
        let quad = ScanQuad {
            corners: [[0.18, 0.16], [0.80, 0.16], [0.84, 0.84], [0.22, 0.84]],
        };
        let warped = warp_perspective(&img, quad, 200, 280);
        assert_eq!(warped.dimensions(), (200, 280));
        // Top-left corner inside warped sheet should be bright paper, not dark desk
        let p = warped.get_pixel(16, 16);
        assert!(p[0] > 180 && p[1] > 180 && p[2] > 180, "got {p:?}");
    }

    #[test]
    fn detect_document_quad_finds_synthetic_sheet() {
        let img = make_synthetic_sheet(360, 270);
        let quad = detect_document_quad(&img).expect("expected quad detection");
        assert!(quad.is_valid_convex());
        // Should sit well inside frame margins and roughly cover the sheet
        assert!(quad.corners[0][0] > 0.10 && quad.corners[0][0] < 0.35);
        assert!(quad.corners[2][0] > 0.65 && quad.corners[2][0] < 0.92);
    }

    #[test]
    fn magic_and_bw_filters_normalize_shadow_and_preserve_text() {
        let mut img = RgbaImage::new(240, 180);
        for y in 0..180 {
            for x in 0..240 {
                // Strong left-to-right lamp gradient + synthetic webcam ISO grain (±16)
                let paper = (115 + (x * 120 / 240)) as i32;
                let grain = (((x * 37 + y * 91) % 33) as i32) - 16;
                let is_ink = (82..90).contains(&y) && (40..160).contains(&x);
                let is_stamp = (120..145).contains(&y) && (165..205).contains(&x);
                let (r, g, b) = if is_ink {
                    let v = (paper - 100 + grain / 3).clamp(0, 255) as u8;
                    (v, v, v)
                } else if is_stamp {
                    (
                        (paper + 10).clamp(0, 255) as u8,
                        (paper - 85).clamp(0, 255) as u8,
                        (paper - 85).clamp(0, 255) as u8,
                    )
                } else {
                    (
                        (paper + grain).clamp(0, 255) as u8,
                        (paper + (grain * 3 / 4)).clamp(0, 255) as u8,
                        (paper - grain / 2).clamp(0, 255) as u8,
                    )
                };
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }

        let mut magic = img.clone();
        apply_scan_filter(
            &mut magic,
            &ScanProcessOptions {
                filter: ScanFilterPreset::DocumentMagic,
                ..Default::default()
            },
        );
        // Bleached margins should be pure clean white despite shadow & ISO grain
        let left_bg = magic.get_pixel(25, 25);
        let right_bg = magic.get_pixel(210, 25);
        let ink = magic.get_pixel(100, 86);
        let stamp = magic.get_pixel(185, 132);
        assert!(left_bg[0] >= 250 && left_bg[1] >= 250 && left_bg[2] >= 250, "left_bg={left_bg:?}");
        assert!(right_bg[0] >= 250, "right_bg={right_bg:?}");
        assert!(ink[0] <= 85, "ink={ink:?}");
        assert!(stamp[0] > stamp[1].saturating_add(40), "stamp={stamp:?}");

        let mut bw = img.clone();
        apply_scan_filter(
            &mut bw,
            &ScanProcessOptions {
                filter: ScanFilterPreset::BlackAndWhite,
                ..Default::default()
            },
        );
        // Blank margin must have zero salt-and-pepper noise speckles
        for yy in 10..60 {
            for xx in 10..230 {
                assert_eq!(bw.get_pixel(xx, yy)[0], 255, "speckle at ({xx},{yy})");
            }
        }
        assert_eq!(bw.get_pixel(100, 86)[0], 0);

        let mut lighten = img;
        apply_scan_filter(
            &mut lighten,
            &ScanProcessOptions {
                filter: ScanFilterPreset::Lighten,
                ..Default::default()
            },
        );
        assert!(lighten.get_pixel(25, 25)[0] > 195);
    }

    #[test]
    fn colorful_dark_bordered_poster_auto_frames_and_avoids_cyan_cast() {
        // Synthetic dark-red/black bordered poster on a gray desk (like a printed gym poster)
        let (w, h) = (360u32, 270u32);
        let mut img = RgbaImage::from_pixel(w, h, Rgba([92, 95, 102, 255]));
        for y in 28..242 {
            for x in 42..318 {
                let is_red_banner = y < 65 || y > 210 || x < 68 || x > 292;
                let is_black_text = (110..124).contains(&y) && (95..265).contains(&x);
                let px = if is_black_text {
                    Rgba([22, 22, 24, 255])
                } else if is_red_banner {
                    Rgba([168, 28, 32, 255])
                } else {
                    Rgba([228, 230, 233, 255])
                };
                img.put_pixel(x, y, px);
            }
        }

        let quad = detect_document_quad(&img).expect("expected colorful poster quad");
        assert!(quad.is_valid_convex());
        // Should lock near outer poster edges (~0.11..0.88 in x, ~0.10..0.90 in y)
        assert!(quad.corners[0][0] < 0.17 && quad.corners[0][1] < 0.17, "tl={:?}", quad.corners[0]);
        assert!(quad.corners[2][0] > 0.82 && quad.corners[2][1] > 0.82, "br={:?}", quad.corners[2]);

        let mut magic = warp_perspective(&img, quad, 320, 240);
        apply_scan_filter(
            &mut magic,
            &ScanProcessOptions {
                filter: ScanFilterPreset::DocumentMagic,
                ..Default::default()
            },
        );
        // White center must be neutral white (ZERO cyan cast!)
        let white_px = magic.get_pixel(160, 150);
        assert!(
            white_px[0] >= 245 && white_px[1] >= 245 && white_px[2] >= 245,
            "white_px={white_px:?}"
        );
        assert!(
            (white_px[0] as i32 - white_px[2] as i32).abs() <= 12,
            "cyan cast detected: {white_px:?}"
        );
        // Red banner must stay vivid red, not washed cyan/pink
        let red_px = magic.get_pixel(160, 18);
        assert!(
            red_px[0] > red_px[1].saturating_add(70) && red_px[0] > red_px[2].saturating_add(70),
            "red_px={red_px:?}"
        );
        // Black text stays deep black
        let text_px = magic.get_pixel(160, 102);
        assert!(text_px[0] <= 60 && text_px[1] <= 60 && text_px[2] <= 60, "text_px={text_px:?}");
    }

    #[test]
    fn sharpness_score_prefers_crisp_edges_over_blur() {
        let crisp = make_synthetic_sheet(320, 240);
        let blurred = image::imageops::blur(&crisp, 2.5);
        assert!(
            frame_sharpness_score(&crisp) > frame_sharpness_score(&blurred) * 1.5,
            "crisp={} blurred={}",
            frame_sharpness_score(&crisp),
            frame_sharpness_score(&blurred)
        );
    }

    #[test]
    fn average_aligned_frames_reduces_noise() {
        let mut frames = Vec::new();
        for f in 0..4i32 {
            let mut im = RgbaImage::new(32, 32);
            let sign = if f % 2 == 0 { 16 } else { -16 };
            for y in 0..32 {
                for x in 0..32 {
                    let v = (180 + sign).clamp(0, 255) as u8;
                    im.put_pixel(x, y, Rgba([v, v, v, 255]));
                }
            }
            frames.push(im);
        }
        let avg = average_aligned_frames(&frames).unwrap();
        assert_eq!(avg.get_pixel(10, 10)[0], 180);
    }

    #[test]
    fn motion_score_distinguishes_steady_and_moved_frames() {
        let a = make_synthetic_sheet(160, 120);
        let t1 = downsample_luma_thumb(&a, 48, 36);
        let t2 = downsample_luma_thumb(&a, 48, 36);
        assert!(frame_motion_score(&t1, &t2) < 1e-5);

        let b = flip_horizontal(&a);
        let shifted = image::imageops::crop_imm(&b, 18, 0, 140, 120).to_image();
        let t3 = downsample_luma_thumb(&shifted, 48, 36);
        assert!(frame_motion_score(&t1, &t3) > 0.02);
    }

    #[test]
    fn process_scan_frame_inserts_cleanly_into_pdf() {
        let img = make_synthetic_sheet(400, 300);
        let processed = process_scan_frame(&img, &ScanProcessOptions::default()).unwrap();
        assert_eq!(processed.mime, "image/jpeg");
        assert!(!processed.encoded_bytes.is_empty());

        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let mut pages = Dictionary::new();
        pages.set("Type", Object::Name(b"Pages".to_vec()));
        pages.set("Kids", Object::Array(Vec::new()));
        pages.set("Count", Object::Integer(0));
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let mut cat = Dictionary::new();
        cat.set("Type", Object::Name(b"Catalog".to_vec()));
        cat.set("Pages", Object::Reference(pages_id));
        let cat_id = doc.add_object(Object::Dictionary(cat));
        doc.trailer.set("Root", Object::Reference(cat_id));

        let paper = effective_paper_for_image(
            Some(PaperSize::A4),
            processed.rgba.width(),
            processed.rgba.height(),
        );
        let created = insert_images_as_pages(&mut doc, &[processed.encoded_bytes], 0, paper).unwrap();
        assert_eq!(created, vec![0]);
        assert_eq!(doc.get_pages().len(), 1);
    }
}
