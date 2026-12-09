use crate::error::Result;
use crate::ops::images::{add_image_to_page, ImagePlacement};
use crate::ops::{append_page_operations, decode_pdf_string, ensure_standard_font, page_id_at};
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DigitalSignatureInfo {
    pub field_object_id: (u32, u16),
    pub sig_dict_id: Option<(u32, u16)>,
    pub field_name: String,
    pub signer_name: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact_info: Option<String>,
    pub signing_time: Option<String>,
    pub sub_filter: Option<String>,
    pub has_crypto_bytes: bool,
    pub byte_range: Option<[i64; 4]>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogSignaturePerms {
    pub has_perms: bool,
    /// `None` = none, `Some(1..=3)` = `/DocMDP` `/TransformParams /P` permission level.
    pub doc_mdp_access_permissions: Option<i64>,
    pub has_ur3: bool,
    pub sig_flags: i64,
}

pub fn list_digital_signatures(doc: &Document) -> Vec<DigitalSignatureInfo> {
    let mut out = Vec::new();
    let Ok(cat) = doc.catalog() else {
        return out;
    };
    let acro = match cat.get(b"AcroForm") {
        Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
        Ok(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    let Some(acro_dict) = acro else {
        return out;
    };
    let fields = match acro_dict.get(b"Fields") {
        Ok(Object::Array(arr)) => arr.clone(),
        Ok(Object::Reference(id)) => doc
            .get_object(*id)
            .ok()
            .and_then(|o| o.as_array().ok())
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    for f in fields {
        let Ok(fid) = f.as_reference() else {
            continue;
        };
        let Ok(fdict) = doc.get_dictionary(fid) else {
            continue;
        };
        if fdict.get(b"FT").ok().and_then(|o| o.as_name().ok()) != Some(b"Sig") {
            continue;
        }
        let field_name = fdict
            .get(b"T")
            .ok()
            .and_then(decode_pdf_string)
            .unwrap_or_else(|| format!("Sig_{}", fid.0));
        let (sig_dict_id, sig_dict_opt) = match fdict.get(b"V") {
            Ok(Object::Reference(sid)) => (Some(*sid), doc.get_dictionary(*sid).ok()),
            Ok(Object::Dictionary(d)) => (None, Some(d)),
            _ => (None, None),
        };
        let (signer_name, reason, location, contact_info, signing_time, sub_filter, has_crypto_bytes, byte_range) =
            if let Some(sd) = sig_dict_opt {
                let br = sd.get(b"ByteRange").ok().and_then(|o| o.as_array().ok()).and_then(|arr| {
                    if arr.len() == 4 {
                        Some([
                            arr[0].as_i64().unwrap_or(0),
                            arr[1].as_i64().unwrap_or(0),
                            arr[2].as_i64().unwrap_or(0),
                            arr[3].as_i64().unwrap_or(0),
                        ])
                    } else {
                        None
                    }
                });
                let has_contents = sd
                    .get(b"Contents")
                    .ok()
                    .and_then(|o| match o {
                        Object::String(b, _) => Some(!b.is_empty()),
                        _ => None,
                    })
                    .unwrap_or(false);
                (
                    sd.get(b"Name").ok().and_then(decode_pdf_string),
                    sd.get(b"Reason").ok().and_then(decode_pdf_string),
                    sd.get(b"Location").ok().and_then(decode_pdf_string),
                    sd.get(b"ContactInfo").ok().and_then(decode_pdf_string),
                    sd.get(b"M").ok().and_then(decode_pdf_string),
                    sd.get(b"SubFilter").ok().and_then(decode_pdf_string),
                    has_contents,
                    br,
                )
            } else {
                (None, None, None, None, None, None, false, None)
            };

        out.push(DigitalSignatureInfo {
            field_object_id: fid,
            sig_dict_id,
            field_name,
            signer_name,
            reason,
            location,
            contact_info,
            signing_time,
            sub_filter,
            has_crypto_bytes,
            byte_range,
        });
    }
    out
}

pub fn update_signature_metadata(
    doc: &mut Document,
    field_id: ObjectId,
    signer: Option<&str>,
    reason: Option<&str>,
    location: Option<&str>,
    contact: Option<&str>,
) -> Result<()> {
    let v_ref = doc
        .get_dictionary(field_id)?
        .get(b"V")
        .ok()
        .and_then(|o| o.as_reference().ok());
    let sig_id = match v_ref {
        Some(sid) => sid,
        None => {
            let mut sd = Dictionary::new();
            sd.set("Type", Object::Name(b"Sig".to_vec()));
            sd.set("Filter", Object::Name(b"Adobe.PPKLite".to_vec()));
            let sid = doc.add_object(Object::Dictionary(sd));
            doc.get_dictionary_mut(field_id)?
                .set("V", Object::Reference(sid));
            sid
        }
    };
    let sd = doc.get_dictionary_mut(sig_id)?;
    let set_opt = |d: &mut Dictionary, key: &str, val: Option<&str>| {
        match val.map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => d.set(key, lopdf::text_string(v)),
            None => {
                d.remove(key.as_bytes());
            }
        }
    };
    set_opt(sd, "Name", signer);
    set_opt(sd, "Reason", reason);
    set_opt(sd, "Location", location);
    set_opt(sd, "ContactInfo", contact);
    Ok(())
}

pub fn remove_digital_signature(doc: &mut Document, field_id: ObjectId) -> Result<bool> {
    let mut removed = false;
    let cat_id = doc.trailer.get(b"Root")?.as_reference()?;
    let acro_ref = doc
        .get_dictionary(cat_id)?
        .get(b"AcroForm")
        .ok()
        .and_then(|o| o.as_reference().ok());
    if let Some(aid) = acro_ref {
        if let Ok(af) = doc.get_dictionary_mut(aid) {
            if let Ok(Object::Array(fields)) = af.get_mut(b"Fields") {
                let before = fields.len();
                fields.retain(|o| o.as_reference().ok() != Some(field_id));
                if fields.len() != before {
                    removed = true;
                }
                if fields.is_empty() {
                    af.set("SigFlags", Object::Integer(0));
                }
            }
        }
    }
    for pid in crate::ops::page_ids(doc) {
        if let Ok(pdict) = doc.get_dictionary_mut(pid) {
            if let Ok(Object::Array(annots)) = pdict.get_mut(b"Annots") {
                let before = annots.len();
                annots.retain(|o| o.as_reference().ok() != Some(field_id));
                if annots.len() != before {
                    removed = true;
                }
            }
        }
    }
    Ok(removed)
}

pub fn read_catalog_signature_perms(doc: &Document) -> CatalogSignaturePerms {
    let Ok(cat) = doc.catalog() else {
        return CatalogSignaturePerms::default();
    };
    let sig_flags = match cat.get(b"AcroForm") {
        Ok(Object::Reference(id)) => doc
            .get_dictionary(*id)
            .ok()
            .and_then(|af| af.get(b"SigFlags").ok())
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0),
        _ => 0,
    };
    let perms_dict = match cat.get(b"Perms") {
        Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
        Ok(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    let Some(pd) = perms_dict else {
        return CatalogSignaturePerms {
            has_perms: false,
            doc_mdp_access_permissions: None,
            has_ur3: false,
            sig_flags,
        };
    };
    let has_ur3 = pd.has(b"UR3");
    let doc_mdp_access_permissions = pd.get(b"DocMDP").ok().and_then(|o| match o {
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        Object::Dictionary(d) => Some(d),
        _ => None,
    }).and_then(|sig_d| {
        let refs = sig_d.get(b"Reference").ok()?.as_array().ok()?;
        let first = refs.first()?;
        let rdict = match first {
            Object::Reference(rid) => doc.get_dictionary(*rid).ok()?,
            Object::Dictionary(d) => d,
            _ => return None,
        };
        let tp = match rdict.get(b"TransformParams").ok()? {
            Object::Reference(tid) => doc.get_dictionary(*tid).ok()?,
            Object::Dictionary(d) => d,
            _ => return None,
        };
        tp.get(b"P").ok().and_then(|v| v.as_i64().ok())
    });
    CatalogSignaturePerms {
        has_perms: true,
        doc_mdp_access_permissions,
        has_ur3,
        sig_flags,
    }
}

pub fn write_catalog_signature_perms(
    doc: &mut Document,
    doc_mdp_level: Option<i64>,
    sig_flags: Option<i64>,
) -> Result<()> {
    let cat_id = doc.trailer.get(b"Root")?.as_reference()?;
    if let Some(level) = doc_mdp_level {
        let clamped = level.clamp(1, 3);
        let mut tp = Dictionary::new();
        tp.set("Type", Object::Name(b"TransformParams".to_vec()));
        tp.set("V", Object::Name(b"1.2".to_vec()));
        tp.set("P", Object::Integer(clamped));

        let mut sig_ref = Dictionary::new();
        sig_ref.set("Type", Object::Name(b"SigRef".to_vec()));
        sig_ref.set("TransformMethod", Object::Name(b"DocMDP".to_vec()));
        sig_ref.set("TransformParams", Object::Dictionary(tp));

        let mut sig_dict = Dictionary::new();
        sig_dict.set("Type", Object::Name(b"Sig".to_vec()));
        sig_dict.set("Filter", Object::Name(b"Adobe.PPKLite".to_vec()));
        sig_dict.set("SubFilter", Object::Name(b"adbe.pkcs7.detached".to_vec()));
        sig_dict.set("Reference", Object::Array(vec![Object::Dictionary(sig_ref)]));
        let sig_id = doc.add_object(Object::Dictionary(sig_dict));

        let mut perms = match doc.get_dictionary(cat_id)?.get(b"Perms").ok().cloned() {
            Some(Object::Dictionary(d)) => d,
            Some(Object::Reference(id)) => doc.get_dictionary(id)?.clone(),
            _ => Dictionary::new(),
        };
        perms.set("DocMDP", Object::Reference(sig_id));
        doc.get_dictionary_mut(cat_id)?
            .set("Perms", Object::Dictionary(perms));
    } else {
        if let Ok(cat) = doc.get_dictionary_mut(cat_id) {
            if let Ok(Object::Dictionary(perms)) = cat.get_mut(b"Perms") {
                perms.remove(b"DocMDP");
                if perms.is_empty() {
                    cat.remove(b"Perms");
                }
            } else {
                cat.remove(b"Perms");
            }
        }
    }

    if let Some(flags) = sig_flags {
        let acro_id = match doc.get_dictionary(cat_id)?.get(b"AcroForm").ok().cloned() {
            Some(Object::Reference(id)) => id,
            _ => {
                let mut af = Dictionary::new();
                af.set("Fields", Object::Array(vec![]));
                let id = doc.add_object(Object::Dictionary(af));
                doc.get_dictionary_mut(cat_id)?
                    .set("AcroForm", Object::Reference(id));
                id
            }
        };
        if let Ok(af) = doc.get_dictionary_mut(acro_id) {
            af.set("SigFlags", Object::Integer(flags.clamp(0, 3)));
        }
    }
    Ok(())
}
