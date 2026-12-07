use crate::error::Result;
use crate::ops::images::{add_image_to_page, ImagePlacement};
use crate::ops::{append_page_operations, ensure_standard_font, page_id_at};
use chrono::Utc;
use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SignatureAppearance {
    /// Normalized or page-space strokes (`0.0..1.0` normalized inside the signature rect).
    DrawnStrokes(Vec<Vec<(f32, f32)>>),
    TypedText {
        text: String,
        color_rgb: [u8; 3],
    },
    ImageBytes(Vec<u8>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignatureOptions {
    pub signer_name: String,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub include_timestamp_caption: bool,
    pub add_acroform_sig_field: bool,
}

impl Default for SignatureOptions {
    fn default() -> Self {
        Self {
            signer_name: "Authorized Signer".into(),
            reason: None,
            location: None,
            include_timestamp_caption: true,
            add_acroform_sig_field: true,
        }
    }
}

pub fn add_signature(
    doc: &mut Document,
    page_idx: usize,
    rect: [f64; 4], // [x, y, width, height]
    appearance: &SignatureAppearance,
    opts: &SignatureOptions,
) -> Result<Option<ObjectId>> {
    let page_id = page_id_at(doc, page_idx)?;
    let [x, y, w, h] = [rect[0], rect[1], rect[2].max(20.0), rect[3].max(16.0)];

    match appearance {
        SignatureAppearance::ImageBytes(bytes) => {
            let cap_h = if opts.include_timestamp_caption { 12.0 } else { 0.0 };
            add_image_to_page(
                doc,
                page_idx,
                bytes,
                ImagePlacement {
                    x_pt: x,
                    y_pt: y + cap_h,
                    width_pt: w,
                    height_pt: (h - cap_h).max(10.0),
                    rotation_deg: 0.0,
                },
            )?;
        }
        SignatureAppearance::DrawnStrokes(strokes) => {
            let mut ops = vec![
                Operation::new("q", vec![]),
                Operation::new("RG", vec![Object::Real(0.05), Object::Real(0.12), Object::Real(0.45)]),
                Operation::new("w", vec![Object::Real(1.8)]),
                Operation::new("J", vec![Object::Integer(1)]),
                Operation::new("j", vec![Object::Integer(1)]),
            ];
            let pad_top = if opts.include_timestamp_caption { 12.0 } else { 0.0 };
            let draw_h = (h - pad_top).max(8.0);
            for stroke in strokes {
                if stroke.is_empty() {
                    continue;
                }
                let p0 = stroke[0];
                ops.push(Operation::new(
                    "m",
                    vec![
                        Object::Real(x + (p0.0 as f64) * w),
                        Object::Real(y + pad_top + (p0.1 as f64) * draw_h),
                    ],
                ));
                for pt in stroke.iter().skip(1) {
                    ops.push(Operation::new(
                        "l",
                        vec![
                            Object::Real(x + (pt.0 as f64) * w),
                            Object::Real(y + pad_top + (pt.1 as f64) * draw_h),
                        ],
                    ));
                }
                ops.push(Operation::new("S", vec![]));
            }
            ops.push(Operation::new("Q", vec![]));
            append_page_operations(doc, page_id, ops)?;
        }
        SignatureAppearance::TypedText { text, color_rgb } => {
            let font_alias = ensure_standard_font(doc, page_id, "Times-Italic")?;
            let font_size = (h * 0.48).clamp(10.0, 28.0);
            let ty = y + if opts.include_timestamp_caption { 14.0 } else { h * 0.3 };
            let ops = vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "rg",
                    vec![
                        Object::Real(color_rgb[0] as f64 / 255.0),
                        Object::Real(color_rgb[1] as f64 / 255.0),
                        Object::Real(color_rgb[2] as f64 / 255.0),
                    ],
                ),
                Operation::new("BT", vec![]),
                Operation::new(
                    "Tf",
                    vec![Object::Name(font_alias.into_bytes()), Object::Real(font_size)],
                ),
                Operation::new(
                    "Tm",
                    vec![
                        Object::Real(1.0),
                        Object::Real(0.0),
                        Object::Real(0.0),
                        Object::Real(1.0),
                        Object::Real(x + 4.0),
                        Object::Real(ty),
                    ],
                ),
                Operation::new("Tj", vec![lopdf::text_string(text)]),
                Operation::new("ET", vec![]),
                Operation::new("Q", vec![]),
            ];
            append_page_operations(doc, page_id, ops)?;
        }
    }

    if opts.include_timestamp_caption {
        let cap_font = ensure_standard_font(doc, page_id, "Helvetica")?;
        let stamp = format!(
            "Signed by {} | {}",
            opts.signer_name,
            Utc::now().format("%Y-%m-%d %H:%M UTC")
        );
        let ops = vec![
            Operation::new("q", vec![]),
            Operation::new("rg", vec![Object::Real(0.25), Object::Real(0.25), Object::Real(0.28)]),
            Operation::new("BT", vec![]),
            Operation::new(
                "Tf",
                vec![Object::Name(cap_font.into_bytes()), Object::Real(7.5)],
            ),
            Operation::new(
                "Tm",
                vec![
                    Object::Real(1.0),
                    Object::Real(0.0),
                    Object::Real(0.0),
                    Object::Real(1.0),
                    Object::Real(x + 2.0),
                    Object::Real(y + 2.0),
                ],
            ),
            Operation::new("Tj", vec![lopdf::text_string(&stamp)]),
            Operation::new("ET", vec![]),
            Operation::new("Q", vec![]),
        ];
        append_page_operations(doc, page_id, ops)?;
    }

    if opts.add_acroform_sig_field {
        let field_id = prepare_acroform_signature_field(doc, page_idx, rect, opts)?;
        return Ok(Some(field_id));
    }
    Ok(None)
}

pub fn prepare_acroform_signature_field(
    doc: &mut Document,
    page_idx: usize,
    rect: [f64; 4],
    opts: &SignatureOptions,
) -> Result<ObjectId> {
    let page_id = page_id_at(doc, page_idx)?;
    let mut sig_dict = Dictionary::new();
    sig_dict.set("Type", Object::Name(b"Sig".to_vec()));
    sig_dict.set("Filter", Object::Name(b"Adobe.PPKLite".to_vec()));
    sig_dict.set("SubFilter", Object::Name(b"adbe.pkcs7.detached".to_vec()));
    sig_dict.set("Name", lopdf::text_string(&opts.signer_name));
    if let Some(reason) = &opts.reason {
        sig_dict.set("Reason", lopdf::text_string(reason));
    }
    if let Some(loc) = &opts.location {
        sig_dict.set("Location", lopdf::text_string(loc));
    }
    let sig_id = doc.add_object(Object::Dictionary(sig_dict));

    let [x, y, w, h] = rect;
    let mut widget = Dictionary::new();
    widget.set("Type", Object::Name(b"Annot".to_vec()));
    widget.set("Subtype", Object::Name(b"Widget".to_vec()));
    widget.set("FT", Object::Name(b"Sig".to_vec()));
    widget.set(
        "T",
        lopdf::text_string(&format!("Signature_{}", Utc::now().timestamp_millis())),
    );
    widget.set(
        "Rect",
        Object::Array(vec![
            Object::Real(x),
            Object::Real(y),
            Object::Real(x + w),
            Object::Real(y + h),
        ]),
    );
    widget.set("P", Object::Reference(page_id));
    widget.set("V", Object::Reference(sig_id));
    let widget_id = doc.add_object(Object::Dictionary(widget));

    // Attach widget to page Annots
    let mut annots = match doc.get_dictionary(page_id)?.get(b"Annots").ok().cloned() {
        Some(Object::Array(a)) => a,
        Some(Object::Reference(id)) => doc.get_object(id)?.as_array().cloned().unwrap_or_default(),
        _ => Vec::new(),
    };
    annots.push(Object::Reference(widget_id));
    doc.get_dictionary_mut(page_id)?
        .set("Annots", Object::Array(annots));

    // Attach to Catalog AcroForm
    if let Ok(cat_id) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) {
        let acro_id = match doc.get_dictionary(cat_id)?.get(b"AcroForm").ok().cloned() {
            Some(Object::Reference(id)) => id,
            _ => {
                let mut af = Dictionary::new();
                af.set("Fields", Object::Array(vec![]));
                af.set("SigFlags", Object::Integer(3));
                let id = doc.add_object(Object::Dictionary(af));
                doc.get_dictionary_mut(cat_id)?
                    .set("AcroForm", Object::Reference(id));
                id
            }
        };
        if let Ok(af) = doc.get_dictionary_mut(acro_id) {
            let mut fields = af
                .get(b"Fields")
                .ok()
                .and_then(|o| o.as_array().ok())
                .cloned()
                .unwrap_or_default();
            fields.push(Object::Reference(widget_id));
            af.set("Fields", Object::Array(fields));
            af.set("SigFlags", Object::Integer(3));
        }
    }

    Ok(widget_id)
}
