use crate::error::{CoreError, Result};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

pub mod codes;
pub mod export;
pub mod fonts;
pub mod formulas;
pub mod fs_props;
pub mod images;
pub mod links;
pub mod merge;
pub mod metadata;
pub mod pages;
pub mod scan;
pub mod sign;
pub mod svg;
pub mod tables;
pub mod text;
pub mod vectors;
pub mod watermark;

pub fn page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().into_values().collect()
}

pub fn page_id_at(doc: &Document, page_idx: usize) -> Result<ObjectId> {
    let ids = page_ids(doc);
    let total = ids.len();
    ids.into_iter()
        .nth(page_idx)
        .ok_or(CoreError::PageOutOfRange(page_idx, total))
}

pub fn page_media_box(doc: &Document, page_id: ObjectId) -> [f64; 4] {
    crate::mmap_doc::read_inherited_box(doc, page_id, b"MediaBox")
        .unwrap_or([0.0, 0.0, 612.0, 792.0])
}

pub fn page_dimensions_pt(doc: &Document, page_idx: usize) -> Result<(f64, f64)> {
    let page_id = page_id_at(doc, page_idx)?;
    let mb = page_media_box(doc, page_id);
    Ok(((mb[2] - mb[0]).abs(), (mb[3] - mb[1]).abs()))
}

pub fn collect_page_resource_dicts<'a>(doc: &'a Document, page_id: ObjectId) -> Vec<&'a Dictionary> {
    let mut dicts = Vec::new();
    if let Ok((res_opt, res_ids)) = doc.get_page_resources(page_id) {
        if let Some(d) = res_opt {
            dicts.push(d);
        }
        for rid in res_ids {
            if let Ok(d) = doc.get_dictionary(rid) {
                dicts.push(d);
            }
        }
    }
    dicts
}

pub fn read_inherited_resources(doc: &Document, mut obj_id: ObjectId) -> Option<Dictionary> {
    for _ in 0..16 {
        let dict = doc.get_dictionary(obj_id).ok()?;
        if let Ok(res_obj) = dict.get(b"Resources") {
            let resolved = match res_obj {
                Object::Reference(r) => doc.get_dictionary(*r).ok(),
                Object::Dictionary(d) => Some(d),
                _ => None,
            };
            if let Some(d) = resolved {
                return Some(d.clone());
            }
        }
        obj_id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

pub fn ensure_page_resources_dict(doc: &mut Document, page_id: ObjectId) -> Result<ObjectId> {
    let existing = {
        let page = doc.get_dictionary(page_id)?;
        page.get(b"Resources").ok().cloned()
    };
    match existing {
        Some(Object::Reference(res_id)) => Ok(res_id),
        Some(Object::Dictionary(dict)) => {
            let res_id = doc.add_object(Object::Dictionary(dict));
            doc.get_dictionary_mut(page_id)?
                .set("Resources", Object::Reference(res_id));
            Ok(res_id)
        }
        _ => {
            let inherited = read_inherited_resources(doc, page_id);
            let res_id = doc.add_object(Object::Dictionary(inherited.unwrap_or_default()));
            doc.get_dictionary_mut(page_id)?
                .set("Resources", Object::Reference(res_id));
            Ok(res_id)
        }
    }
}

pub fn ensure_resource_subdict(
    doc: &mut Document,
    page_id: ObjectId,
    subdict_key: &[u8],
) -> Result<ObjectId> {
    let res_id = ensure_page_resources_dict(doc, page_id)?;
    let existing = {
        let res = doc.get_dictionary(res_id)?;
        res.get(subdict_key).ok().cloned()
    };
    match existing {
        Some(Object::Reference(id)) => Ok(id),
        Some(Object::Dictionary(dict)) => {
            let id = doc.add_object(Object::Dictionary(dict));
            doc.get_dictionary_mut(res_id)?
                .set(subdict_key.to_vec(), Object::Reference(id));
            Ok(id)
        }
        _ => {
            let id = doc.add_object(Object::Dictionary(Dictionary::new()));
            doc.get_dictionary_mut(res_id)?
                .set(subdict_key.to_vec(), Object::Reference(id));
            Ok(id)
        }
    }
}

pub fn ensure_standard_font(doc: &mut Document, page_id: ObjectId, base_font: &str) -> Result<String> {
    let font_dict_id = ensure_resource_subdict(doc, page_id, b"Font")?;
    let existing_name = {
        let fonts = doc.get_dictionary(font_dict_id)?;
        fonts.iter().find_map(|(k, v)| {
            let resolved = match v {
                Object::Reference(r) => doc.get_dictionary(*r).ok(),
                Object::Dictionary(d) => Some(d),
                _ => None,
            }?;
            let bf = resolved.get(b"BaseFont").ok()?.as_name().ok()?;
            if bf == base_font.as_bytes() {
                Some(String::from_utf8_lossy(k).into_owned())
            } else {
                None
            }
        })
    };
    if let Some(name) = existing_name {
        return Ok(name);
    }

    let alias = {
        let fonts = doc.get_dictionary(font_dict_id)?;
        let mut idx = 1usize;
        loop {
            let candidate = format!("PedeFont{idx}");
            if !fonts.has(candidate.as_bytes()) {
                break candidate;
            }
            idx += 1;
        }
    };

    let mut fdict = Dictionary::new();
    fdict.set("Type", Object::Name(b"Font".to_vec()));
    fdict.set("Subtype", Object::Name(b"Type1".to_vec()));
    fdict.set("BaseFont", Object::Name(base_font.as_bytes().to_vec()));
    fdict.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
    let fobj_id = doc.add_object(Object::Dictionary(fdict));
    doc.get_dictionary_mut(font_dict_id)?
        .set(alias.as_bytes().to_vec(), Object::Reference(fobj_id));
    Ok(alias)
}

pub fn append_page_operations(doc: &mut Document, page_id: ObjectId, extra_ops: Vec<Operation>) -> Result<()> {
    let raw = doc.get_page_content_with_limit(page_id, 64 * 1024 * 1024).unwrap_or_default();
    let mut ops = if raw.is_empty() {
        Vec::new()
    } else {
        Content::decode(&raw).map(|c| c.operations).unwrap_or_default()
    };
    ops.extend(extra_ops);
    let encoded = Content { operations: ops }.encode()?;
    replace_page_content_stream(doc, page_id, encoded)
}

pub fn prepend_page_operations(doc: &mut Document, page_id: ObjectId, pre_ops: Vec<Operation>) -> Result<()> {
    let raw = doc.get_page_content_with_limit(page_id, 64 * 1024 * 1024).unwrap_or_default();
    let existing = if raw.is_empty() {
        Vec::new()
    } else {
        Content::decode(&raw).map(|c| c.operations).unwrap_or_default()
    };
    let mut ops = Vec::with_capacity(pre_ops.len() + existing.len() + 2);
    ops.extend(pre_ops);
    if !existing.is_empty() {
        ops.push(Operation::new("q", vec![]));
        ops.extend(existing);
        ops.push(Operation::new("Q", vec![]));
    }
    let encoded = Content { operations: ops }.encode()?;
    replace_page_content_stream(doc, page_id, encoded)
}

pub fn replace_page_content_stream(doc: &mut Document, page_id: ObjectId, bytes: Vec<u8>) -> Result<()> {
    let mut stream = Stream::new(Dictionary::new(), bytes);
    let _ = stream.compress();
    let content_id = doc.add_object(Object::Stream(stream));
    doc.get_dictionary_mut(page_id)?
        .set("Contents", Object::Reference(content_id));
    Ok(())
}

pub fn decode_pdf_string(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes, _) => Some(lopdf::decode_text_string(obj).unwrap_or_else(|_| {
            String::from_utf8_lossy(bytes).into_owned()
        })),
        Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
        _ => None,
    }
}
