use crate::error::{CoreError, Result};
use crate::mmap_doc::obj_to_f64;
use crate::ops::{page_dimensions_pt, page_id_at};
use lopdf::content::Content;
use lopdf::Document;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PathSegment {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    CurveTo(f64, f64, f64, f64, f64, f64),
    Close,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfVectorObject {
    pub index: usize,
    /// Bounding box in PDF page points `[x, y, width, height]` (bottom-left origin).
    pub bbox_pt: [f64; 4],
    pub fill_rgb: Option<[u8; 3]>,
    pub stroke_rgb: Option<[u8; 3]>,
    pub stroke_width: f64,
    pub even_odd: bool,
    pub segments: Vec<PathSegment>,
}

#[derive(Clone, Copy)]
struct GraphicsState {
    ctm: [f64; 6],
    fill_rgb: [u8; 3],
    stroke_rgb: [u8; 3],
    line_width: f64,
}

impl Default for GraphicsState {
    fn default() -> Self {
        Self {
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill_rgb: [0, 0, 0],
            stroke_rgb: [0, 0, 0],
            line_width: 1.0,
        }
    }
}

pub fn list_page_vectors(doc: &Document, page_idx: usize) -> Result<Vec<PdfVectorObject>> {
    let page_id = page_id_at(doc, page_idx)?;
    let raw = doc
        .get_page_content_with_limit(page_id, 64 * 1024 * 1024)
        .unwrap_or_default();
    let Ok(content) = Content::decode(&raw) else {
        return Ok(Vec::new());
    };

    let mut state = GraphicsState::default();
    let mut stack: Vec<GraphicsState> = Vec::new();
    let mut current_path: Vec<PathSegment> = Vec::new();
    let mut cur_pt = (0.0f64, 0.0f64);
    let mut objects = Vec::new();

    for op in content.operations {
        match op.operator.as_str() {
            "q" => stack.push(state),
            "Q" => {
                if let Some(prev) = stack.pop() {
                    state = prev;
                }
            }
            "cm" if op.operands.len() >= 6 => {
                if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
                    obj_to_f64(&op.operands[0]),
                    obj_to_f64(&op.operands[1]),
                    obj_to_f64(&op.operands[2]),
                    obj_to_f64(&op.operands[3]),
                    obj_to_f64(&op.operands[4]),
                    obj_to_f64(&op.operands[5]),
                ) {
                    state.ctm = mul_mat(state.ctm, [a, b, c, d, e, f]);
                }
            }
            "w" if !op.operands.is_empty() => {
                if let Some(w) = obj_to_f64(&op.operands[0]) {
                    state.line_width = w.abs();
                }
            }
            "rg" if op.operands.len() >= 3 => {
                state.fill_rgb = rgb_from_ops(&op.operands);
            }
            "RG" if op.operands.len() >= 3 => {
                state.stroke_rgb = rgb_from_ops(&op.operands);
            }
            "g" if !op.operands.is_empty() => {
                if let Some(g) = obj_to_f64(&op.operands[0]) {
                    let v = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
                    state.fill_rgb = [v, v, v];
                }
            }
            "G" if !op.operands.is_empty() => {
                if let Some(g) = obj_to_f64(&op.operands[0]) {
                    let v = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
                    state.stroke_rgb = [v, v, v];
                }
            }
            "m" if op.operands.len() >= 2 => {
                if let (Some(x), Some(y)) = (obj_to_f64(&op.operands[0]), obj_to_f64(&op.operands[1])) {
                    let p = apply_mat(state.ctm, x, y);
                    cur_pt = p;
                    current_path.push(PathSegment::MoveTo(p.0, p.1));
                }
            }
            "l" if op.operands.len() >= 2 => {
                if let (Some(x), Some(y)) = (obj_to_f64(&op.operands[0]), obj_to_f64(&op.operands[1])) {
                    let p = apply_mat(state.ctm, x, y);
                    cur_pt = p;
                    current_path.push(PathSegment::LineTo(p.0, p.1));
                }
            }
            "c" if op.operands.len() >= 6 => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x3), Some(y3)) = (
                    obj_to_f64(&op.operands[0]),
                    obj_to_f64(&op.operands[1]),
                    obj_to_f64(&op.operands[2]),
                    obj_to_f64(&op.operands[3]),
                    obj_to_f64(&op.operands[4]),
                    obj_to_f64(&op.operands[5]),
                ) {
                    let p1 = apply_mat(state.ctm, x1, y1);
                    let p2 = apply_mat(state.ctm, x2, y2);
                    let p3 = apply_mat(state.ctm, x3, y3);
                    cur_pt = p3;
                    current_path.push(PathSegment::CurveTo(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1));
                }
            }
            "v" if op.operands.len() >= 4 => {
                if let (Some(x2), Some(y2), Some(x3), Some(y3)) = (
                    obj_to_f64(&op.operands[0]),
                    obj_to_f64(&op.operands[1]),
                    obj_to_f64(&op.operands[2]),
                    obj_to_f64(&op.operands[3]),
                ) {
                    let p2 = apply_mat(state.ctm, x2, y2);
                    let p3 = apply_mat(state.ctm, x3, y3);
                    current_path.push(PathSegment::CurveTo(
                        cur_pt.0, cur_pt.1, p2.0, p2.1, p3.0, p3.1,
                    ));
                    cur_pt = p3;
                }
            }
            "y" if op.operands.len() >= 4 => {
                if let (Some(x1), Some(y1), Some(x3), Some(y3)) = (
                    obj_to_f64(&op.operands[0]),
                    obj_to_f64(&op.operands[1]),
                    obj_to_f64(&op.operands[2]),
                    obj_to_f64(&op.operands[3]),
                ) {
                    let p1 = apply_mat(state.ctm, x1, y1);
                    let p3 = apply_mat(state.ctm, x3, y3);
                    current_path.push(PathSegment::CurveTo(p1.0, p1.1, p3.0, p3.1, p3.0, p3.1));
                    cur_pt = p3;
                }
            }
            "re" if op.operands.len() >= 4 => {
                if let (Some(x), Some(y), Some(w), Some(h)) = (
                    obj_to_f64(&op.operands[0]),
                    obj_to_f64(&op.operands[1]),
                    obj_to_f64(&op.operands[2]),
                    obj_to_f64(&op.operands[3]),
                ) {
                    let p0 = apply_mat(state.ctm, x, y);
                    let p1 = apply_mat(state.ctm, x + w, y);
                    let p2 = apply_mat(state.ctm, x + w, y + h);
                    let p3 = apply_mat(state.ctm, x, y + h);
                    current_path.push(PathSegment::MoveTo(p0.0, p0.1));
                    current_path.push(PathSegment::LineTo(p1.0, p1.1));
                    current_path.push(PathSegment::LineTo(p2.0, p2.1));
                    current_path.push(PathSegment::LineTo(p3.0, p3.1));
                    current_path.push(PathSegment::Close);
                    cur_pt = p0;
                }
            }
            "h" => current_path.push(PathSegment::Close),
            "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                if op.operator == "s" || op.operator == "b" || op.operator == "b*" {
                    current_path.push(PathSegment::Close);
                }
                if op.operator != "n" && !current_path.is_empty() {
                    let (do_fill, do_stroke, even_odd) = match op.operator.as_str() {
                        "S" | "s" => (false, true, false),
                        "f" | "F" => (true, false, false),
                        "f*" => (true, false, true),
                        "B" | "b" => (true, true, false),
                        "B*" | "b*" => (true, true, true),
                        _ => (false, false, false),
                    };
                    if let Some(bbox) = compute_bbox(&current_path) {
                        objects.push(PdfVectorObject {
                            index: objects.len(),
                            bbox_pt: bbox,
                            fill_rgb: do_fill.then_some(state.fill_rgb),
                            stroke_rgb: do_stroke.then_some(state.stroke_rgb),
                            stroke_width: state.line_width.max(0.5),
                            even_odd,
                            segments: std::mem::take(&mut current_path),
                        });
                    }
                }
                current_path.clear();
            }
            _ => {}
        }
    }

    Ok(objects)
}

/// Converts a `PdfVectorObject` to a clean, tight-viewBox SVG document (Y-down coordinate system).
pub fn export_vector_to_svg(vector: &PdfVectorObject, page_height_pt: f64) -> String {
    let min_x = vector.bbox_pt[0];
    let min_y_pdf = vector.bbox_pt[1];
    let w = vector.bbox_pt[2].max(1.0);
    let h = vector.bbox_pt[3].max(1.0);
    let pad = if vector.stroke_rgb.is_some() {
        vector.stroke_width * 0.5 + 1.0
    } else {
        1.0
    };

    // Flip PDF bottom-left Y to SVG top-left Y
    let svg_top = page_height_pt - (min_y_pdf + h);

    let mut d = String::new();
    for seg in &vector.segments {
        match *seg {
            PathSegment::MoveTo(x, y) => {
                let sy = page_height_pt - y;
                let _ = write!(d, "M{:.3} {:.3} ", x, sy);
            }
            PathSegment::LineTo(x, y) => {
                let sy = page_height_pt - y;
                let _ = write!(d, "L{:.3} {:.3} ", x, sy);
            }
            PathSegment::CurveTo(x1, y1, x2, y2, x3, y3) => {
                let _ = write!(
                    d,
                    "C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} ",
                    x1,
                    page_height_pt - y1,
                    x2,
                    page_height_pt - y2,
                    x3,
                    page_height_pt - y3
                );
            }
            PathSegment::Close => {
                d.push_str("Z ");
            }
        }
    }

    let fill_attr = match vector.fill_rgb {
        Some([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
        None => "none".to_string(),
    };
    let stroke_attr = match vector.stroke_rgb {
        Some([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
        None => "none".to_string(),
    };
    let fill_rule = if vector.even_odd { "evenodd" } else { "nonzero" };

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{:.3} {:.3} {:.3} {:.3}" width="{:.3}" height="{:.3}">
  <path d="{}" fill="{}" fill-rule="{}" stroke="{}" stroke-width="{:.3}" stroke-linecap="round" stroke-linejoin="round" />
</svg>
"#,
        min_x - pad,
        svg_top - pad,
        w + pad * 2.0,
        h + pad * 2.0,
        w + pad * 2.0,
        h + pad * 2.0,
        d.trim(),
        fill_attr,
        fill_rule,
        stroke_attr,
        vector.stroke_width
    )
}

pub fn export_page_vector_by_index_to_svg(
    doc: &Document,
    page_idx: usize,
    vector_idx: usize,
) -> Result<String> {
    let (_, page_h) = page_dimensions_pt(doc, page_idx)?;
    let vectors = list_page_vectors(doc, page_idx)?;
    let vec_obj = vectors
        .get(vector_idx)
        .ok_or_else(|| CoreError::ObjectNotFound(format!("vector #{vector_idx} on page {page_idx}")))?;
    Ok(export_vector_to_svg(vec_obj, page_h))
}

fn compute_bbox(segs: &[PathSegment]) -> Option<[f64; 4]> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut has_pts = false;

    let mut push = |x: f64, y: f64| {
        has_pts = true;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    };

    for s in segs {
        match *s {
            PathSegment::MoveTo(x, y) | PathSegment::LineTo(x, y) => push(x, y),
            PathSegment::CurveTo(x1, y1, x2, y2, x3, y3) => {
                push(x1, y1);
                push(x2, y2);
                push(x3, y3);
            }
            PathSegment::Close => {}
        }
    }
    has_pts.then_some([min_x, min_y, (max_x - min_x).max(0.5), (max_y - min_y).max(0.5)])
}

fn rgb_from_ops(ops: &[lopdf::Object]) -> [u8; 3] {
    let r = obj_to_f64(&ops[0]).unwrap_or(0.0).clamp(0.0, 1.0);
    let g = obj_to_f64(&ops[1]).unwrap_or(0.0).clamp(0.0, 1.0);
    let b = obj_to_f64(&ops[2]).unwrap_or(0.0).clamp(0.0, 1.0);
    [(r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8]
}

fn mul_mat(m1: [f64; 6], m2: [f64; 6]) -> [f64; 6] {
    [
        m2[0] * m1[0] + m2[1] * m1[2],
        m2[0] * m1[1] + m2[1] * m1[3],
        m2[2] * m1[0] + m2[3] * m1[2],
        m2[2] * m1[1] + m2[3] * m1[3],
        m2[4] * m1[0] + m2[5] * m1[2] + m1[4],
        m2[4] * m1[1] + m2[5] * m1[3] + m1[5],
    ]
}

fn apply_mat(m: [f64; 6], x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
