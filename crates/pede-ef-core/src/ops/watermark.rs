use crate::error::Result;
use crate::ops::images::embed_image_xobject;
use crate::ops::{
    append_page_operations, ensure_resource_subdict, ensure_standard_font, page_id_at,
    page_media_box, prepend_page_operations,
};
use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WatermarkSource {
    Text {
        text: String,
        font_name: String,
        font_size_pt: f64,
        color_rgb: [u8; 3],
    },
    Image {
        image_bytes: Vec<u8>,
        base_width_pt: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatermarkAnchor {
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WatermarkTiling {
    Single {
        anchor: WatermarkAnchor,
        offset_x_pt: f64,
        offset_y_pt: f64,
    },
    Grid {
        gap_x_pt: f64,
        gap_y_pt: f64,
        stagger_rows: bool,
        margin_pt: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatermarkSpec {
    pub source: WatermarkSource,
    pub scale: f64,
    pub angle_deg: f64,
    pub opacity: f64,
    pub tiling: WatermarkTiling,
    pub behind_content: bool,
}

impl Default for WatermarkSpec {
    fn default() -> Self {
        Self {
            source: WatermarkSource::Text {
                text: "CONFIDENTIAL".into(),
                font_name: "Helvetica-Bold".into(),
                font_size_pt: 44.0,
                color_rgb: [120, 128, 145],
            },
            scale: 1.0,
            angle_deg: 35.0,
            opacity: 0.25,
            tiling: WatermarkTiling::Grid {
                gap_x_pt: 220.0,
                gap_y_pt: 180.0,
                stagger_rows: true,
                margin_pt: 36.0,
            },
            behind_content: false,
        }
    }
}

pub fn compute_watermark_positions(
    page_w_pt: f64,
    page_h_pt: f64,
    tiling: &WatermarkTiling,
) -> Vec<(f64, f64)> {
    match tiling {
        WatermarkTiling::Single {
            anchor,
            offset_x_pt,
            offset_y_pt,
        } => {
            let (bx, by) = match anchor {
                WatermarkAnchor::Center => (page_w_pt * 0.5, page_h_pt * 0.5),
                WatermarkAnchor::TopLeft => (page_w_pt * 0.18, page_h_pt * 0.82),
                WatermarkAnchor::TopRight => (page_w_pt * 0.82, page_h_pt * 0.82),
                WatermarkAnchor::BottomLeft => (page_w_pt * 0.18, page_h_pt * 0.18),
                WatermarkAnchor::BottomRight => (page_w_pt * 0.82, page_h_pt * 0.18),
            };
            vec![(bx + offset_x_pt, by + offset_y_pt)]
        }
        WatermarkTiling::Grid {
            gap_x_pt,
            gap_y_pt,
            stagger_rows,
            margin_pt,
        } => {
            let step_x = gap_x_pt.clamp(24.0, 2000.0);
            let step_y = gap_y_pt.clamp(24.0, 2000.0);
            let m = margin_pt.clamp(-200.0, page_w_pt.min(page_h_pt) * 0.45);
            let mut pts = Vec::new();
            let mut row_idx = 0usize;
            let mut y = m + step_y * 0.25;
            while y <= page_h_pt - m + 1.0 {
                let row_shift = if *stagger_rows && (row_idx % 2 == 1) {
                    step_x * 0.5
                } else {
                    0.0
                };
                let mut x = m + step_x * 0.25 + row_shift;
                while x <= page_w_pt - m + 1.0 {
                    pts.push((x, y));
                    x += step_x;
                }
                row_idx += 1;
                y += step_y;
            }
            if pts.is_empty() {
                pts.push((page_w_pt * 0.5, page_h_pt * 0.5));
            }
            pts
        }
    }
}

fn ensure_ext_gstate(doc: &mut Document, page_id: ObjectId, opacity: f64) -> Result<String> {
    let gs_dict_id = ensure_resource_subdict(doc, page_id, b"ExtGState")?;
    let name = {
        let dict = doc.get_dictionary(gs_dict_id)?;
        let mut i = 1usize;
        loop {
            let cand = format!("WmGS{i}");
            if !dict.has(cand.as_bytes()) {
                break cand;
            }
            i += 1;
        }
    };
    let op = opacity.clamp(0.01, 1.0);
    let mut gs = Dictionary::new();
    gs.set("Type", Object::Name(b"ExtGState".to_vec()));
    gs.set("ca", Object::Real(op));
    gs.set("CA", Object::Real(op));
    gs.set("BM", Object::Name(b"Normal".to_vec()));
    let gs_id = doc.add_object(Object::Dictionary(gs));
    doc.get_dictionary_mut(gs_dict_id)?
        .set(name.as_bytes().to_vec(), Object::Reference(gs_id));
    Ok(name)
}

pub fn apply_watermark(
    doc: &mut Document,
    pages: &[usize],
    spec: &WatermarkSpec,
) -> Result<usize> {
    if pages.is_empty() {
        return Ok(0);
    }
    let scale = spec.scale.clamp(0.1, 8.0);
    let rad = spec.angle_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();

    // Embed shared image XObject once across all target pages
    let embedded_img = match &spec.source {
        WatermarkSource::Image {
            image_bytes,
            base_width_pt,
        } => {
            let (id, px_w, px_h) = embed_image_xobject(doc, image_bytes)?;
            let w = base_width_pt.clamp(12.0, 2400.0) * scale;
            let aspect = (px_h.max(1) as f64) / (px_w.max(1) as f64);
            let h = (w * aspect).max(4.0);
            Some((id, w, h))
        }
        WatermarkSource::Text { .. } => None,
    };

    let mut applied = 0usize;
    for &pidx in pages {
        let page_id = page_id_at(doc, pidx)?;
        let [mx0, my0, mx1, my1] = page_media_box(doc, page_id);
        let pw = (mx1 - mx0).abs().max(10.0);
        let ph = (my1 - my0).abs().max(10.0);
        let positions = compute_watermark_positions(pw, ph, &spec.tiling);
        let gs_name = ensure_ext_gstate(doc, page_id, spec.opacity)?;

        let mut ops = vec![
            Operation::new("q", vec![]),
            Operation::new("gs", vec![Object::Name(gs_name.into_bytes())]),
        ];

        match &spec.source {
            WatermarkSource::Text {
                text,
                font_name,
                font_size_pt,
                color_rgb,
            } => {
                if text.trim().is_empty() {
                    continue;
                }
                let f_alias = ensure_standard_font(doc, page_id, font_name)?;
                let sz = (font_size_pt.clamp(4.0, 240.0) * scale).clamp(4.0, 480.0);
                let est_w = text.chars().count() as f64 * sz * 0.52;
                let est_h = sz * 0.72;

                ops.push(Operation::new(
                    "rg",
                    vec![
                        Object::Real(color_rgb[0] as f64 / 255.0),
                        Object::Real(color_rgb[1] as f64 / 255.0),
                        Object::Real(color_rgb[2] as f64 / 255.0),
                    ],
                ));
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new(
                    "Tf",
                    vec![Object::Name(f_alias.into_bytes()), Object::Real(sz)],
                ));

                for (cx_rel, cy_rel) in positions {
                    let cx = mx0.min(mx1) + cx_rel;
                    let cy = my0.min(my1) + cy_rel;
                    // Center rotated baseline around (cx, cy)
                    let dx = -(est_w * 0.5) * cos + (est_h * 0.35) * sin;
                    let dy = -(est_w * 0.5) * sin - (est_h * 0.35) * cos;
                    ops.push(Operation::new(
                        "Tm",
                        vec![
                            Object::Real(cos),
                            Object::Real(sin),
                            Object::Real(-sin),
                            Object::Real(cos),
                            Object::Real(cx + dx),
                            Object::Real(cy + dy),
                        ],
                    ));
                    ops.push(Operation::new("Tj", vec![lopdf::text_string(text)]));
                }
                ops.push(Operation::new("ET", vec![]));
            }
            WatermarkSource::Image { .. } => {
                let (xobj_id, w, h) = embedded_img.expect("embedded image present");
                let xobj_dict_id = ensure_resource_subdict(doc, page_id, b"XObject")?;
                let img_name = {
                    let dict = doc.get_dictionary(xobj_dict_id)?;
                    let mut i = 1usize;
                    loop {
                        let cand = format!("WmImg{i}");
                        if !dict.has(cand.as_bytes()) {
                            break cand;
                        }
                        i += 1;
                    }
                };
                doc.get_dictionary_mut(xobj_dict_id)?
                    .set(img_name.as_bytes().to_vec(), Object::Reference(xobj_id));

                let a = w * cos;
                let b = w * sin;
                let c = -h * sin;
                let d = h * cos;
                for (cx_rel, cy_rel) in positions {
                    let cx = mx0.min(mx1) + cx_rel;
                    let cy = my0.min(my1) + cy_rel;
                    let e = cx - 0.5 * (a + c);
                    let f = cy - 0.5 * (b + d);
                    ops.push(Operation::new("q", vec![]));
                    ops.push(Operation::new(
                        "cm",
                        vec![
                            Object::Real(a),
                            Object::Real(b),
                            Object::Real(c),
                            Object::Real(d),
                            Object::Real(e),
                            Object::Real(f),
                        ],
                    ));
                    ops.push(Operation::new(
                        "Do",
                        vec![Object::Name(img_name.as_bytes().to_vec())],
                    ));
                    ops.push(Operation::new("Q", vec![]));
                }
            }
        }

        ops.push(Operation::new("Q", vec![]));
        if spec.behind_content {
            prepend_page_operations(doc, page_id, ops)?;
        } else {
            append_page_operations(doc, page_id, ops)?;
        }
        applied += 1;
    }

    Ok(applied)
}
