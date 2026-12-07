use crate::cache::CachedFrame;
use lopdf::Document;
use pede_ef_core::ops::images::list_page_images;
use pede_ef_core::ops::links::list_page_links;
use pede_ef_core::ops::page_dimensions_pt;
use pede_ef_core::ops::text::list_page_text_runs;
use pede_ef_core::ops::vectors::list_page_vectors;

/// Pure-Rust structural wireframe renderer used as a resilient fallback whenever `pdfium.dll` is absent.
pub fn render_wireframe_page(doc: &Document, page_index: usize, zoom: f32) -> CachedFrame {
    let (pw, ph) = page_dimensions_pt(doc, page_index).unwrap_or((612.0, 792.0));
    let scale = (zoom.clamp(0.1, 4.0) * 96.0 / 72.0) as f64;
    let w = (pw * scale).round().clamp(32.0, 4096.0) as u32;
    let h = (ph * scale).round().clamp(32.0, 4096.0) as u32;

    let mut rgba = vec![255u8; (w as usize) * (h as usize) * 4];

    // Border around page
    draw_rect_outline(&mut rgba, w, h, 0, 0, w as i32 - 1, h as i32 - 1, [180, 185, 195, 255]);

    if let Ok(vectors) = list_page_vectors(doc, page_index) {
        for v in vectors {
            let x0 = (v.bbox_pt[0] * scale) as i32;
            let y0 = ((ph - (v.bbox_pt[1] + v.bbox_pt[3])) * scale) as i32;
            let x1 = ((v.bbox_pt[0] + v.bbox_pt[2]) * scale) as i32;
            let y1 = ((ph - v.bbox_pt[1]) * scale) as i32;
            draw_rect_outline(&mut rgba, w, h, x0, y0, x1, y1, [60, 130, 220, 255]);
        }
    }

    if let Ok(images) = list_page_images(doc, page_index) {
        for im in images {
            if let Some(bb) = im.bbox_pt {
                let x0 = (bb[0] * scale) as i32;
                let y0 = ((ph - (bb[1] + bb[3])) * scale) as i32;
                let x1 = ((bb[0] + bb[2]) * scale) as i32;
                let y1 = ((ph - bb[1]) * scale) as i32;
                draw_rect_outline(&mut rgba, w, h, x0, y0, x1, y1, [16, 185, 129, 255]);
            }
        }
    }

    if let Ok(runs) = list_page_text_runs(doc, page_index) {
        for r in runs {
            let x0 = (r.x_pt * scale) as i32;
            let y0 = ((ph - r.y_pt - r.font_size) * scale) as i32;
            let x1 = ((r.x_pt + r.est_width_pt) * scale) as i32;
            let y1 = ((ph - r.y_pt) * scale) as i32;
            draw_rect_outline(&mut rgba, w, h, x0, y0, x1, y1, [50, 55, 65, 255]);
        }
    }

    if let Ok(links) = list_page_links(doc, page_index) {
        for l in links {
            let x0 = (l.rect[0] * scale) as i32;
            let y0 = ((ph - l.rect[3]) * scale) as i32;
            let x1 = (l.rect[2] * scale) as i32;
            let y1 = ((ph - l.rect[1]) * scale) as i32;
            draw_rect_outline(&mut rgba, w, h, x0, y0, x1, y1, [59, 130, 246, 255]);
        }
    }

    CachedFrame {
        width: w,
        height: h,
        rgba,
        used_pdfium: false,
    }
}

fn draw_rect_outline(
    buf: &mut [u8],
    w: u32,
    h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
) {
    let lx = x0.min(x1).clamp(0, w as i32 - 1);
    let rx = x0.max(x1).clamp(0, w as i32 - 1);
    let ty = y0.min(y1).clamp(0, h as i32 - 1);
    let by = y0.max(y1).clamp(0, h as i32 - 1);

    for x in lx..=rx {
        put_px(buf, w, h, x, ty, color);
        put_px(buf, w, h, x, by, color);
    }
    for y in ty..=by {
        put_px(buf, w, h, lx, y, color);
        put_px(buf, w, h, rx, y, color);
    }
}

fn put_px(buf: &mut [u8], w: u32, h: u32, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || (x as u32) >= w || (y as u32) >= h {
        return;
    }
    let idx = ((y as u32) * w + (x as u32)) as usize * 4;
    if idx + 4 <= buf.len() {
        buf[idx..idx + 4].copy_from_slice(&color);
    }
}
