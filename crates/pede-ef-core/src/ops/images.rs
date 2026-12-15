use crate::error::{CoreError, Result};
use crate::mmap_doc::obj_to_f64;
use crate::ops::pages::PaperSize;
use crate::ops::{
    append_page_operations, ensure_resource_subdict, page_id_at, page_ids, page_media_box,
    replace_page_content_stream,
};
use image::{ColorType, DynamicImage, GenericImageView, ImageEncoder};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Cursor;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OriginalImageFormat {
    Jpeg,
    Jp2,
    Png,
    Raw,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfImageInfo {
    pub xobject_name: String,
    pub object_id: (u32, u16),
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub color_space: String,
    pub filter: String,
    pub original_format: OriginalImageFormat,
    /// Bounding box in PDF page points `[x, y, width, height]` (bottom-left origin).
    pub bbox_pt: Option<[f64; 4]>,
}

#[derive(Debug, Clone)]
pub struct ExtractedImage {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ImagePlacement {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation_deg: f64,
}

pub fn list_page_images(doc: &Document, page_idx: usize) -> Result<Vec<PdfImageInfo>> {
    let page_id = page_id_at(doc, page_idx)?;
    let bboxes = scan_image_placements(doc, page_id);

    let xobj_map = collect_page_image_xobjects(doc, page_id);
    let mut out = Vec::new();
    for (name, obj_id) in xobj_map {
        let Ok(Object::Stream(stream)) = doc.get_object(obj_id) else {
            continue;
        };
        let dict = &stream.dict;
        let width = dict.get(b"Width").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) as u32;
        let height = dict.get(b"Height").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) as u32;
        let color_space = describe_color_space(doc, dict.get(b"ColorSpace").ok());
        let filter = describe_filter(dict.get(b"Filter").ok());
        let original_format = if filter.contains("DCTDecode") {
            OriginalImageFormat::Jpeg
        } else if filter.contains("JPXDecode") {
            OriginalImageFormat::Jp2
        } else if filter.contains("FlateDecode") || filter == "None" {
            OriginalImageFormat::Png
        } else {
            OriginalImageFormat::Raw
        };

        out.push(PdfImageInfo {
            bbox_pt: bboxes.get(&name).copied(),
            xobject_name: name,
            object_id: obj_id,
            pixel_width: width,
            pixel_height: height,
            color_space,
            filter,
            original_format,
        });
    }
    out.sort_by(|a, b| a.xobject_name.cmp(&b.xobject_name));
    Ok(out)
}

/// Extracts the image in its original format (raw JPEG/JP2 bytes untouched, or lossless PNG for Flate/raw).
pub fn extract_image_original(doc: &Document, object_id: ObjectId) -> Result<ExtractedImage> {
    extract_image_with_options(doc, object_id, true, false)
}

/// Extracts the raw image stream without `/SMask` alpha compositing (or untouched JPEG/JP2).
pub fn extract_image_raw_unmasked(doc: &Document, object_id: ObjectId) -> Result<ExtractedImage> {
    extract_image_with_options(doc, object_id, false, false)
}

/// Extracts the image composited onto a pure opaque white `#FFFFFF` background.
pub fn extract_image_flattened_white(doc: &Document, object_id: ObjectId) -> Result<ExtractedImage> {
    extract_image_with_options(doc, object_id, true, true)
}

fn extract_image_with_options(
    doc: &Document,
    object_id: ObjectId,
    apply_smask: bool,
    flatten_white: bool,
) -> Result<ExtractedImage> {
    let stream = match doc.get_object(object_id)? {
        Object::Stream(s) => s,
        _ => return Err(CoreError::ObjectNotFound(format!("{object_id:?}"))),
    };
    let dict = &stream.dict;
    let width = dict.get(b"Width").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) as u32;
    let height = dict.get(b"Height").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) as u32;
    let filter = describe_filter(dict.get(b"Filter").ok());

    if !flatten_white && filter.contains("DCTDecode") {
        return Ok(ExtractedImage {
            bytes: stream.content.clone(),
            extension: "jpg",
            mime: "image/jpeg",
            width,
            height,
        });
    }
    if !flatten_white && filter.contains("JPXDecode") {
        return Ok(ExtractedImage {
            bytes: stream.content.clone(),
            extension: "jp2",
            mime: "image/jp2",
            width,
            height,
        });
    }

    let mut rgba = decode_stream_to_rgba(doc, stream, width, height, apply_smask)?;
    if flatten_white {
        let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
        for px in rgba.chunks_exact(4) {
            let a = px[3] as f32 / 255.0;
            let inv = 1.0 - a;
            rgb.push((px[0] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8);
            rgb.push((px[1] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8);
            rgb.push((px[2] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8);
        }
        let mut png_bytes = Vec::new();
        image::codecs::png::PngEncoder::new(Cursor::new(&mut png_bytes))
            .write_image(&rgb, width, height, ColorType::Rgb8.into())?;
        return Ok(ExtractedImage {
            bytes: png_bytes,
            extension: "png",
            mime: "image/png",
            width,
            height,
        });
    }

    if !apply_smask {
        // Strip alpha into RGB PNG so raw image channels without soft mask are preserved intact
        let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
        for px in rgba.chunks_exact(4) {
            rgb.extend_from_slice(&px[..3]);
        }
        let mut png_bytes = Vec::new();
        image::codecs::png::PngEncoder::new(Cursor::new(&mut png_bytes))
            .write_image(&rgb, width, height, ColorType::Rgb8.into())?;
        rgba = png_bytes;
        return Ok(ExtractedImage {
            bytes: rgba,
            extension: "png",
            mime: "image/png",
            width,
            height,
        });
    }

    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(Cursor::new(&mut png_bytes));
    encoder.write_image(&rgba, width, height, ColorType::Rgba8.into())?;
    Ok(ExtractedImage {
        bytes: png_bytes,
        extension: "png",
        mime: "image/png",
        width,
        height,
    })
}

pub fn extract_image_rgba(doc: &Document, object_id: ObjectId) -> Result<(u32, u32, Vec<u8>)> {
    let extracted = extract_image_original(doc, object_id)?;
    let img = image::load_from_memory(&extracted.bytes)?;
    let (w, h) = img.dimensions();
    Ok((w, h, img.to_rgba8().into_raw()))
}

pub fn embed_image_xobject(doc: &mut Document, image_bytes: &[u8]) -> Result<(ObjectId, u32, u32)> {
    let img = image::load_from_memory(image_bytes)?;
    let (w_px, h_px) = img.dimensions();
    let has_alpha = matches!(
        img.color(),
        ColorType::Rgba8 | ColorType::La8 | ColorType::Rgba16 | ColorType::La16
    );

    let mut image_stream = lopdf::xobject::image_from(image_bytes.to_vec())?;
    if has_alpha {
        let rgba = img.to_rgba8();
        let alpha_pixels: Vec<u8> = rgba.pixels().map(|p| p.0[3]).collect();
        let mut smask_dict = Dictionary::new();
        smask_dict.set("Type", Object::Name(b"XObject".to_vec()));
        smask_dict.set("Subtype", Object::Name(b"Image".to_vec()));
        smask_dict.set("Width", Object::Integer(w_px as i64));
        smask_dict.set("Height", Object::Integer(h_px as i64));
        smask_dict.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
        smask_dict.set("BitsPerComponent", Object::Integer(8));
        let mut smask_stream = lopdf::Stream::new(smask_dict, alpha_pixels);
        let _ = smask_stream.compress();
        let smask_id = doc.add_object(Object::Stream(smask_stream));
        image_stream.dict.set("SMask", Object::Reference(smask_id));
    }

    let xobj_id = doc.add_object(Object::Stream(image_stream));
    Ok((xobj_id, w_px, h_px))
}

pub fn add_image_to_page(
    doc: &mut Document,
    page_idx: usize,
    image_bytes: &[u8],
    placement: ImagePlacement,
) -> Result<String> {
    let page_id = page_id_at(doc, page_idx)?;
    let (xobj_id, _, _) = embed_image_xobject(doc, image_bytes)?;
    let xobj_dict_id = ensure_resource_subdict(doc, page_id, b"XObject")?;
    let name = {
        let dict = doc.get_dictionary(xobj_dict_id)?;
        let mut i = 1usize;
        loop {
            let candidate = format!("ImPede{i}");
            if !dict.has(candidate.as_bytes()) {
                break candidate;
            }
            i += 1;
        }
    };
    doc.get_dictionary_mut(xobj_dict_id)?
        .set(name.as_bytes().to_vec(), Object::Reference(xobj_id));

    let rad = placement.rotation_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();
    let w = placement.width_pt.max(1.0);
    let h = placement.height_pt.max(1.0);
    // Rotate around center of placed rectangle
    let cx = placement.x_pt + w * 0.5;
    let cy = placement.y_pt + h * 0.5;
    let a = w * cos;
    let b = w * sin;
    let c = -h * sin;
    let d = h * cos;
    let e = cx - 0.5 * (a + c);
    let f = cy - 0.5 * (b + d);

    append_page_operations(
        doc,
        page_id,
        vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    Object::Real(a),
                    Object::Real(b),
                    Object::Real(c),
                    Object::Real(d),
                    Object::Real(e),
                    Object::Real(f),
                ],
            ),
            Operation::new("Do", vec![Object::Name(name.as_bytes().to_vec())]),
            Operation::new("Q", vec![]),
        ],
    )?;

    Ok(name)
}

pub fn remove_image_from_page(doc: &mut Document, page_idx: usize, xobject_name: &str) -> Result<bool> {
    let page_id = page_id_at(doc, page_idx)?;
    let raw = doc
        .get_page_content_with_limit(page_id, 64 * 1024 * 1024)
        .unwrap_or_default();
    let mut ops = if raw.is_empty() {
        Vec::new()
    } else {
        Content::decode(&raw).map(|c| c.operations).unwrap_or_default()
    };
    let before = ops.len();
    ops.retain(|op| {
        if op.operator == "Do" {
            if let Some(Object::Name(n)) = op.operands.first() {
                return n.as_slice() != xobject_name.as_bytes();
            }
        }
        true
    });
    let removed = ops.len() != before;
    if removed {
        let encoded = Content { operations: ops }.encode()?;
        replace_page_content_stream(doc, page_id, encoded)?;
    }
    if let Ok(xdict_id) = ensure_resource_subdict(doc, page_id, b"XObject") {
        if let Ok(dict) = doc.get_dictionary_mut(xdict_id) {
            dict.remove(xobject_name.as_bytes());
        }
    }
    Ok(removed)
}

/// Inserts each image as a standalone PDF page at `insert_at` (0-based), allowing full PDF page manipulation.
pub fn insert_images_as_pages(
    doc: &mut Document,
    images: &[Vec<u8>],
    insert_at: usize,
    fit_paper: Option<PaperSize>,
) -> Result<Vec<usize>> {
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let pages_root_id = {
        let cat_id = doc.trailer.get(b"Root")?.as_reference()?;
        doc.get_dictionary(cat_id)?.get(b"Pages")?.as_reference()?
    };

    let mut inserted_page_ids = Vec::with_capacity(images.len());
    for img_bytes in images {
        let decoded = image::load_from_memory(img_bytes)?;
        let (pw_px, ph_px) = decoded.dimensions();
        let img_w_pt = (pw_px as f64) * 72.0 / 96.0;
        let img_h_pt = (ph_px as f64) * 72.0 / 96.0;

        let (page_w, page_h, draw_x, draw_y, draw_w, draw_h) = match fit_paper {
            Some(paper) => {
                let (tw, th) = paper.dimensions_pt();
                let s = (tw / img_w_pt.max(1.0)).min(th / img_h_pt.max(1.0));
                let dw = img_w_pt * s;
                let dh = img_h_pt * s;
                (tw, th, (tw - dw) * 0.5, (th - dh) * 0.5, dw, dh)
            }
            None => (img_w_pt.max(1.0), img_h_pt.max(1.0), 0.0, 0.0, img_w_pt.max(1.0), img_h_pt.max(1.0)),
        };

        let mut page_dict = Dictionary::new();
        page_dict.set("Type", Object::Name(b"Page".to_vec()));
        page_dict.set("Parent", Object::Reference(pages_root_id));
        page_dict.set(
            "MediaBox",
            Object::Array(vec![
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(page_w),
                Object::Real(page_h),
            ]),
        );
        let page_id = doc.add_object(Object::Dictionary(page_dict));
        inserted_page_ids.push((page_id, img_bytes, draw_x, draw_y, draw_w, draw_h));
    }

    // Splice new page IDs into Kids array
    let current_pages = page_ids(doc);
    let pos = insert_at.min(current_pages.len());
    let mut new_kids: Vec<ObjectId> = Vec::with_capacity(current_pages.len() + inserted_page_ids.len());
    new_kids.extend_from_slice(&current_pages[..pos]);
    for (pid, _, _, _, _, _) in &inserted_page_ids {
        new_kids.push(*pid);
    }
    new_kids.extend_from_slice(&current_pages[pos..]);

    {
        let pages_dict = doc.get_dictionary_mut(pages_root_id)?;
        pages_dict.set(
            "Kids",
            Object::Array(new_kids.iter().map(|&id| Object::Reference(id)).collect()),
        );
        pages_dict.set("Count", Object::Integer(new_kids.len() as i64));
    }

    let mut created_indices = Vec::with_capacity(inserted_page_ids.len());
    for (offset, (_pid, bytes, x, y, w, h)) in inserted_page_ids.into_iter().enumerate() {
        let p_idx = pos + offset;
        add_image_to_page(
            doc,
            p_idx,
            bytes,
            ImagePlacement {
                x_pt: x,
                y_pt: y,
                width_pt: w,
                height_pt: h,
                rotation_deg: 0.0,
            },
        )?;
        created_indices.push(p_idx);
    }

    Ok(created_indices)
}

fn collect_page_image_xobjects(doc: &Document, page_id: ObjectId) -> HashMap<String, ObjectId> {
    let mut out = HashMap::new();
    let mut visited = std::collections::HashSet::new();
    for res in crate::ops::collect_page_resource_dicts(doc, page_id) {
        collect_images_from_res_dict(doc, res, &mut out, &mut visited, 0);
    }
    out
}

fn collect_images_from_res_dict(
    doc: &Document,
    res: &Dictionary,
    out: &mut HashMap<String, ObjectId>,
    visited: &mut std::collections::HashSet<ObjectId>,
    depth: u8,
) {
    if depth > 6 {
        return;
    }
    let xobj_dict = match res.get(b"XObject") {
        Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
        Ok(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    let Some(xobjs) = xobj_dict else {
        return;
    };
    for (k, v) in xobjs.iter() {
        let Ok(oid) = v.as_reference() else {
            continue;
        };
        let Ok(Object::Stream(s)) = doc.get_object(oid) else {
            continue;
        };
        let subtype = s.dict.get(b"Subtype").ok().and_then(|o| o.as_name().ok());
        if subtype == Some(b"Image") {
            out.entry(String::from_utf8_lossy(k).into_owned()).or_insert(oid);
        } else if subtype == Some(b"Form") && visited.insert(oid) {
            if let Ok(form_res) = s.dict.get(b"Resources") {
                let res_d = match form_res {
                    Object::Reference(rid) => doc.get_dictionary(*rid).ok(),
                    Object::Dictionary(d) => Some(d),
                    _ => None,
                };
                if let Some(d) = res_d {
                    collect_images_from_res_dict(doc, d, out, visited, depth + 1);
                }
            }
        }
    }
}

fn scan_image_placements(doc: &Document, page_id: ObjectId) -> HashMap<String, [f64; 4]> {
    let mut map = HashMap::new();
    let raw = doc
        .get_page_content_with_limit(page_id, 64 * 1024 * 1024)
        .unwrap_or_default();
    let Ok(content) = Content::decode(&raw) else {
        return map;
    };

    let mut ctm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut stack: Vec<[f64; 6]> = Vec::new();
    for op in content.operations {
        match op.operator.as_str() {
            "q" => stack.push(ctm),
            "Q" => {
                if let Some(prev) = stack.pop() {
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
            "Do" => {
                if let Some(Object::Name(name)) = op.operands.first() {
                    // Unit square [0,0]..[1,1] transformed by CTM
                    let pts = [
                        apply_mat(ctm, 0.0, 0.0),
                        apply_mat(ctm, 1.0, 0.0),
                        apply_mat(ctm, 0.0, 1.0),
                        apply_mat(ctm, 1.0, 1.0),
                    ];
                    let min_x = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
                    let max_x = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
                    let min_y = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
                    let max_y = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
                    map.insert(
                        String::from_utf8_lossy(name).into_owned(),
                        [min_x, min_y, (max_x - min_x).abs(), (max_y - min_y).abs()],
                    );
                }
            }
            _ => {}
        }
    }
    let _ = page_media_box(doc, page_id);
    map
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

fn describe_color_space(doc: &Document, cs_obj: Option<&Object>) -> String {
    match cs_obj {
        Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        Some(Object::Array(arr)) => arr
            .first()
            .and_then(|o| o.as_name().ok())
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .unwrap_or_else(|| "Indexed/Custom".into()),
        Some(Object::Reference(id)) => doc
            .get_object(*id)
            .ok()
            .and_then(|o| o.as_name().ok().map(|n| String::from_utf8_lossy(n).into_owned()))
            .unwrap_or_else(|| "Custom".into()),
        _ => "Unknown".into(),
    }
}

fn describe_filter(f_obj: Option<&Object>) -> String {
    match f_obj {
        Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        Some(Object::Array(arr)) => arr
            .iter()
            .filter_map(|o| o.as_name().ok())
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .collect::<Vec<_>>()
            .join("+"),
        _ => "None".into(),
    }
}

fn decode_stream_to_rgba(
    doc: &Document,
    stream: &lopdf::Stream,
    width: u32,
    height: u32,
    apply_smask: bool,
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 {
        return Err(CoreError::InvalidStructure("image has zero dimensions".into()));
    }
    let raw = stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone());
    let cs = describe_color_space(doc, stream.dict.get(b"ColorSpace").ok());
    let px_count = (width as usize) * (height as usize);

    let alpha: Option<Vec<u8>> = if apply_smask {
        stream
            .dict
            .get(b"SMask")
            .ok()
            .and_then(|o| o.as_reference().ok())
            .and_then(|id| doc.get_object(id).ok())
            .and_then(|o| o.as_stream().ok())
            .and_then(|s| s.decompressed_content().ok())
    } else {
        None
    };

    let mut rgba = vec![255u8; px_count * 4];
    if cs.contains("Gray") && raw.len() >= px_count {
        for i in 0..px_count {
            let g = raw[i];
            rgba[i * 4] = g;
            rgba[i * 4 + 1] = g;
            rgba[i * 4 + 2] = g;
            rgba[i * 4 + 3] = alpha.as_ref().and_then(|a| a.get(i).copied()).unwrap_or(255);
        }
        return Ok(rgba);
    }
    if cs.contains("CMYK") && raw.len() >= px_count * 4 {
        for i in 0..px_count {
            let c = raw[i * 4] as f32 / 255.0;
            let m = raw[i * 4 + 1] as f32 / 255.0;
            let y = raw[i * 4 + 2] as f32 / 255.0;
            let k = raw[i * 4 + 3] as f32 / 255.0;
            rgba[i * 4] = ((1.0 - c) * (1.0 - k) * 255.0) as u8;
            rgba[i * 4 + 1] = ((1.0 - m) * (1.0 - k) * 255.0) as u8;
            rgba[i * 4 + 2] = ((1.0 - y) * (1.0 - k) * 255.0) as u8;
            rgba[i * 4 + 3] = alpha.as_ref().and_then(|a| a.get(i).copied()).unwrap_or(255);
        }
        return Ok(rgba);
    }
    if raw.len() >= px_count * 3 {
        for i in 0..px_count {
            rgba[i * 4] = raw[i * 3];
            rgba[i * 4 + 1] = raw[i * 3 + 1];
            rgba[i * 4 + 2] = raw[i * 3 + 2];
            rgba[i * 4 + 3] = alpha.as_ref().and_then(|a| a.get(i).copied()).unwrap_or(255);
        }
        return Ok(rgba);
    }

    // Fallback: try decoding embedded PNG/TIFF bytes via `image` crate
    if let Ok(dyn_img) = image::load_from_memory(&raw) {
        let conv = DynamicImage::from(dyn_img.to_rgba8()).to_rgba8();
        return Ok(conv.into_raw());
    }

    Err(CoreError::InvalidStructure(format!(
        "unsupported raw image layout ({cs}, {} bytes for {}x{})",
        raw.len(),
        width,
        height
    )))
}
