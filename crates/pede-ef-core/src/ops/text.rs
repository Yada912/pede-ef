use crate::error::{CoreError, Result};
use crate::mmap_doc::obj_to_f64;
use crate::ops::{
    append_page_operations, decode_pdf_string, ensure_standard_font, page_id_at,
    replace_page_content_stream,
};
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, StringFormat};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextRunInfo {
    pub run_index: usize,
    pub op_index: usize,
    pub text: String,
    pub font_name: String,
    pub font_size: f64,
    pub x_pt: f64,
    pub y_pt: f64,
    pub est_width_pt: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextBoxSpec {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub text: String,
    pub font_name: String,
    pub font_size: f64,
    pub color_rgb: [u8; 3],
    pub bg_color_rgb: Option<[u8; 3]>,
    pub border_color_rgb: Option<[u8; 3]>,
    pub rotation_deg: f64,
    pub align: TextAlign,
}

impl Default for TextBoxSpec {
    fn default() -> Self {
        Self {
            x_pt: 72.0,
            y_pt: 700.0,
            width_pt: 240.0,
            height_pt: 60.0,
            text: "New Text Box".into(),
            font_name: "Helvetica".into(),
            font_size: 12.0,
            color_rgb: [0, 0, 0],
            bg_color_rgb: None,
            border_color_rgb: None,
            rotation_deg: 0.0,
            align: TextAlign::Left,
        }
    }
}

pub fn list_page_text_runs(doc: &Document, page_idx: usize) -> Result<Vec<TextRunInfo>> {
    let page_id = page_id_at(doc, page_idx)?;
    let raw = doc
        .get_page_content_with_limit(page_id, 64 * 1024 * 1024)
        .unwrap_or_default();
    let Ok(content) = Content::decode(&raw) else {
        return Ok(Vec::new());
    };

    let mut runs = Vec::new();
    let mut in_text = false;
    let mut ctm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut ctm_stack: Vec<[f64; 6]> = Vec::new();
    let mut render_mode: i64 = 0;
    let mut cur_font = "Helvetica".to_string();
    let mut cur_size = 12.0f64;
    let mut tm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tlm = tm;
    let mut leading = 14.0f64;

    for (op_idx, op) in content.operations.iter().enumerate() {
        match op.operator.as_str() {
            "q" => ctm_stack.push(ctm),
            "Q" => {
                if let Some(prev) = ctm_stack.pop() {
                    ctm = prev;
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
                    ctm = mul_mat(ctm, [a, b, c, d, e, f]);
                }
            }
            "Tr" if !op.operands.is_empty() => {
                if let Ok(m) = op.operands[0].as_i64() {
                    render_mode = m;
                }
            }
            "BT" => {
                in_text = true;
                tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                tlm = tm;
            }
            "ET" => in_text = false,
            "Tf" if op.operands.len() >= 2 => {
                if let Some(Object::Name(n)) = op.operands.first() {
                    cur_font = String::from_utf8_lossy(n).into_owned();
                }
                if let Some(sz) = obj_to_f64(&op.operands[1]) {
                    cur_size = sz.abs().max(1.0);
                }
            }
            "TL" if !op.operands.is_empty() => {
                if let Some(l) = obj_to_f64(&op.operands[0]) {
                    leading = l;
                }
            }
            "Tm" if in_text && op.operands.len() >= 6 => {
                if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
                    obj_to_f64(&op.operands[0]),
                    obj_to_f64(&op.operands[1]),
                    obj_to_f64(&op.operands[2]),
                    obj_to_f64(&op.operands[3]),
                    obj_to_f64(&op.operands[4]),
                    obj_to_f64(&op.operands[5]),
                ) {
                    tm = [a, b, c, d, e, f];
                    tlm = tm;
                }
            }
            "Td" | "TD" if in_text && op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) = (obj_to_f64(&op.operands[0]), obj_to_f64(&op.operands[1])) {
                    if op.operator == "TD" {
                        leading = -ty;
                    }
                    tlm[4] += tx * tlm[0] + ty * tlm[2];
                    tlm[5] += tx * tlm[1] + ty * tlm[3];
                    tm = tlm;
                }
            }
            "T*" if in_text => {
                tlm[5] -= leading;
                tm = tlm;
            }
            "Tj" | "'" | "\"" if in_text => {
                if op.operator == "'" {
                    tlm[5] -= leading;
                    tm = tlm;
                }
                if render_mode == 3 {
                    continue;
                }
                if let Some(obj) = op.operands.last() {
                    if let Some(text) = decode_pdf_string(obj) {
                        let trm = mul_mat(ctm, tm);
                        let scale = (trm[0].hypot(trm[1])).max(0.01);
                        let eff_size = cur_size * scale;
                        let est_w = (text.chars().count() as f64) * eff_size * 0.52;
                        runs.push(TextRunInfo {
                            run_index: runs.len(),
                            op_index: op_idx,
                            text,
                            font_name: cur_font.clone(),
                            font_size: eff_size,
                            x_pt: trm[4],
                            y_pt: trm[5],
                            est_width_pt: est_w.max(8.0),
                        });
                        tm[4] += (est_w / ctm[0].hypot(ctm[1]).max(0.01)).max(0.0);
                    }
                }
            }
            "TJ" if in_text => {
                if render_mode == 3 {
                    continue;
                }
                if let Some(Object::Array(arr)) = op.operands.first() {
                    let mut text = String::new();
                    for item in arr {
                        if let Some(s) = decode_pdf_string(item) {
                            text.push_str(&s);
                        }
                    }
                    if !text.is_empty() {
                        let trm = mul_mat(ctm, tm);
                        let scale = (trm[0].hypot(trm[1])).max(0.01);
                        let eff_size = cur_size * scale;
                        let est_w = (text.chars().count() as f64) * eff_size * 0.52;
                        runs.push(TextRunInfo {
                            run_index: runs.len(),
                            op_index: op_idx,
                            text,
                            font_name: cur_font.clone(),
                            font_size: eff_size,
                            x_pt: trm[4],
                            y_pt: trm[5],
                            est_width_pt: est_w.max(8.0),
                        });
                        tm[4] += (est_w / ctm[0].hypot(ctm[1]).max(0.01)).max(0.0);
                    }
                }
            }
            _ => {}
        }
    }

    Ok(runs)
}

/// Edits a text run in its original font, substituting blank spaces `' '` for any characters
/// missing from that font's glyph set.
pub fn edit_text_run(
    doc: &mut Document,
    page_idx: usize,
    run_index: usize,
    new_text: &str,
) -> Result<()> {
    let runs = list_page_text_runs(doc, page_idx)?;
    let target = runs
        .get(run_index)
        .ok_or_else(|| CoreError::ObjectNotFound(format!("text run #{run_index}")))?
        .clone();

    let page_id = page_id_at(doc, page_idx)?;
    let mut allowed = crate::ops::fonts::font_glyph_charset(doc, page_id, &target.font_name)
        .unwrap_or_default();
    for r in &runs {
        if r.font_name == target.font_name {
            for ch in r.text.chars() {
                allowed.insert(ch);
            }
        }
    }
    let (sanitized, _) = if allowed.is_empty() {
        (new_text.to_string(), Vec::new())
    } else {
        crate::ops::fonts::filter_text_to_existing_glyphs(new_text, &allowed)
    };
    let is_cid = is_font_cid_or_subset(doc, page_id, &target.font_name);

    if !is_cid && sanitized.is_ascii() {
        let raw = doc
            .get_page_content_with_limit(page_id, 64 * 1024 * 1024)
            .unwrap_or_default();
        let mut content = Content::decode(&raw)?;
        if let Some(op) = content.operations.get_mut(target.op_index) {
            match op.operator.as_str() {
                "Tj" | "'" => {
                    op.operands = vec![Object::String(
                        sanitized.as_bytes().to_vec(),
                        StringFormat::Literal,
                    )];
                }
                "TJ" => {
                    op.operands = vec![Object::Array(vec![Object::String(
                        sanitized.as_bytes().to_vec(),
                        StringFormat::Literal,
                    )])];
                }
                _ => {}
            }
            let encoded = content.encode()?;
            replace_page_content_stream(doc, page_id, encoded)?;
            return Ok(());
        }
    }

    // Surgical white-out + overlay keeping original font resource if single-byte, else standard fallback
    let font_alias = if !is_cid {
        target.font_name.clone()
    } else {
        ensure_standard_font(doc, page_id, "Helvetica")?
    };
    let pad = 2.0f64;
    let mut ops = vec![
        Operation::new("q", vec![]),
        Operation::new(
            "rg",
            vec![Object::Real(1.0), Object::Real(1.0), Object::Real(1.0)],
        ),
        Operation::new(
            "re",
            vec![
                Object::Real(target.x_pt - pad),
                Object::Real(target.y_pt - (target.font_size * 0.25)),
                Object::Real(target.est_width_pt + pad * 2.0),
                Object::Real(target.font_size * 1.2),
            ],
        ),
        Operation::new("f", vec![]),
        Operation::new("Q", vec![]),
        Operation::new("q", vec![]),
        Operation::new(
            "rg",
            vec![Object::Real(0.0), Object::Real(0.0), Object::Real(0.0)],
        ),
        Operation::new("BT", vec![]),
        Operation::new(
            "Tf",
            vec![
                Object::Name(font_alias.into_bytes()),
                Object::Real(target.font_size),
            ],
        ),
        Operation::new(
            "Tm",
            vec![
                Object::Real(1.0),
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(1.0),
                Object::Real(target.x_pt),
                Object::Real(target.y_pt),
            ],
        ),
        Operation::new("Tj", vec![lopdf::text_string(&sanitized)]),
        Operation::new("ET", vec![]),
        Operation::new("Q", vec![]),
    ];
    let _ = &mut ops;
    append_page_operations(doc, page_id, ops)
}

pub fn add_text_box(doc: &mut Document, page_idx: usize, spec: &TextBoxSpec) -> Result<()> {
    let page_id = page_id_at(doc, page_idx)?;
    let font_alias = ensure_standard_font(doc, page_id, &spec.font_name)?;
    let font_size = spec.font_size.max(4.0);
    let line_height = font_size * 1.25;
    let lines = wrap_text(&spec.text, spec.width_pt.max(20.0) - 8.0, font_size);

    let mut ops = Vec::new();
    ops.push(Operation::new("q", vec![]));

    if spec.rotation_deg.abs() > 0.01 {
        let rad = spec.rotation_deg.to_radians();
        let cos = rad.cos();
        let sin = rad.sin();
        let cx = spec.x_pt + spec.width_pt * 0.5;
        let cy = spec.y_pt + spec.height_pt * 0.5;
        let tx = cx - cos * cx + sin * cy;
        let ty = cy - sin * cx - cos * cy;
        ops.push(Operation::new(
            "cm",
            vec![
                Object::Real(cos),
                Object::Real(sin),
                Object::Real(-sin),
                Object::Real(cos),
                Object::Real(tx),
                Object::Real(ty),
            ],
        ));
    }

    if let Some(bg) = spec.bg_color_rgb {
        ops.push(Operation::new(
            "rg",
            vec![
                Object::Real(bg[0] as f64 / 255.0),
                Object::Real(bg[1] as f64 / 255.0),
                Object::Real(bg[2] as f64 / 255.0),
            ],
        ));
        ops.push(Operation::new(
            "re",
            vec![
                Object::Real(spec.x_pt),
                Object::Real(spec.y_pt),
                Object::Real(spec.width_pt),
                Object::Real(spec.height_pt),
            ],
        ));
        ops.push(Operation::new("f", vec![]));
    }

    if let Some(border) = spec.border_color_rgb {
        ops.push(Operation::new(
            "RG",
            vec![
                Object::Real(border[0] as f64 / 255.0),
                Object::Real(border[1] as f64 / 255.0),
                Object::Real(border[2] as f64 / 255.0),
            ],
        ));
        ops.push(Operation::new("w", vec![Object::Real(1.0)]));
        ops.push(Operation::new(
            "re",
            vec![
                Object::Real(spec.x_pt),
                Object::Real(spec.y_pt),
                Object::Real(spec.width_pt),
                Object::Real(spec.height_pt),
            ],
        ));
        ops.push(Operation::new("S", vec![]));
    }

    ops.push(Operation::new(
        "rg",
        vec![
            Object::Real(spec.color_rgb[0] as f64 / 255.0),
            Object::Real(spec.color_rgb[1] as f64 / 255.0),
            Object::Real(spec.color_rgb[2] as f64 / 255.0),
        ],
    ));
    ops.push(Operation::new("BT", vec![]));
    ops.push(Operation::new(
        "Tf",
        vec![
            Object::Name(font_alias.into_bytes()),
            Object::Real(font_size),
        ],
    ));

    let top_y = spec.y_pt + spec.height_pt - font_size - 4.0;
    for (i, line) in lines.iter().enumerate() {
        let est_w = (line.chars().count() as f64) * font_size * 0.52;
        let lx = match spec.align {
            TextAlign::Left => spec.x_pt + 4.0,
            TextAlign::Center => spec.x_pt + (spec.width_pt - est_w).max(4.0) * 0.5,
            TextAlign::Right => (spec.x_pt + spec.width_pt - est_w - 4.0).max(spec.x_pt + 4.0),
        };
        let ly = top_y - (i as f64) * line_height;
        ops.push(Operation::new(
            "Tm",
            vec![
                Object::Real(1.0),
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(1.0),
                Object::Real(lx),
                Object::Real(ly),
            ],
        ));
        ops.push(Operation::new("Tj", vec![lopdf::text_string(line)]));
    }

    ops.push(Operation::new("ET", vec![]));
    ops.push(Operation::new("Q", vec![]));
    append_page_operations(doc, page_id, ops)
}

fn wrap_text(text: &str, max_width_pt: f64, font_size: f64) -> Vec<String> {
    let chars_per_line = ((max_width_pt / (font_size * 0.52)).floor() as usize).max(4);
    let mut lines = Vec::new();
    for para in text.lines() {
        let mut current = String::new();
        for word in para.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else if current.len() + 1 + word.len() <= chars_per_line {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn is_font_cid_or_subset(doc: &Document, page_id: lopdf::ObjectId, res_name: &str) -> bool {
    let mut fdict_found = None;
    for res in crate::ops::collect_page_resource_dicts(doc, page_id) {
        let font_dict = match res.get(b"Font") {
            Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
            Ok(Object::Dictionary(d)) => Some(d),
            _ => None,
        };
        if let Some(fonts) = font_dict {
            if let Ok(fobj) = fonts.get(res_name.as_bytes()) {
                fdict_found = match fobj {
                    Object::Reference(id) => doc.get_dictionary(*id).ok(),
                    Object::Dictionary(d) => Some(d),
                    _ => None,
                };
                if fdict_found.is_some() {
                    break;
                }
            }
        }
    }
    let Some(fd) = fdict_found else {
        return true;
    };
    let subtype = fd
        .get(b"Subtype")
        .ok()
        .and_then(|o| o.as_name().ok())
        .unwrap_or(b"");
    if subtype == b"Type0" {
        return true;
    }
    let base = fd
        .get(b"BaseFont")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_default();
    base.contains('+')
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
