use crate::error::{CoreError, Result};
use crate::mmap_doc::obj_to_f64;
use crate::ops::{decode_pdf_string, page_id_at};
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum LinkTarget {
    Uri(String),
    GoToPage(usize),
    Other(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfLinkInfo {
    pub annot_index: usize,
    pub object_id: (u32, u16),
    pub rect: [f64; 4],
    pub target: LinkTarget,
}

pub fn list_page_links(doc: &Document, page_idx: usize) -> Result<Vec<PdfLinkInfo>> {
    let page_id = page_id_at(doc, page_idx)?;
    let annot_ids = resolve_page_annot_ids(doc, page_id);
    let page_map: Vec<ObjectId> = doc.get_pages().into_values().collect();

    let mut out = Vec::new();
    for (idx, aid) in annot_ids.into_iter().enumerate() {
        let Ok(dict) = doc.get_dictionary(aid) else {
            continue;
        };
        let is_link = dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            .is_some_and(|n| n == b"Link");
        if !is_link {
            continue;
        }
        let rect = dict
            .get(b"Rect")
            .ok()
            .and_then(|o| o.as_array().ok())
            .and_then(|arr| {
                if arr.len() >= 4 {
                    Some([
                        obj_to_f64(&arr[0])?,
                        obj_to_f64(&arr[1])?,
                        obj_to_f64(&arr[2])?,
                        obj_to_f64(&arr[3])?,
                    ])
                } else {
                    None
                }
            })
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);

        let target = parse_link_target(doc, dict, &page_map);
        out.push(PdfLinkInfo {
            annot_index: idx,
            object_id: aid,
            rect,
            target,
        });
    }
    Ok(out)
}

pub fn add_link(doc: &mut Document, page_idx: usize, rect: [f64; 4], target: LinkTarget) -> Result<ObjectId> {
    let page_id = page_id_at(doc, page_idx)?;
    let page_ids = crate::ops::page_ids(doc);

    let mut annot = Dictionary::new();
    annot.set("Type", Object::Name(b"Annot".to_vec()));
    annot.set("Subtype", Object::Name(b"Link".to_vec()));
    annot.set(
        "Rect",
        Object::Array(rect.iter().map(|&v| Object::Real(v)).collect()),
    );
    annot.set(
        "Border",
        Object::Array(vec![Object::Integer(0), Object::Integer(0), Object::Integer(0)]),
    );

    apply_target_to_dict(&mut annot, &target, &page_ids)?;
    let annot_id = doc.add_object(Object::Dictionary(annot));

    let mut annots_arr = match doc.get_dictionary(page_id)?.get(b"Annots").ok().cloned() {
        Some(Object::Reference(arr_id)) => doc
            .get_object(arr_id)?
            .as_array()
            .cloned()
            .unwrap_or_default(),
        Some(Object::Array(arr)) => arr,
        _ => Vec::new(),
    };
    annots_arr.push(Object::Reference(annot_id));
    doc.get_dictionary_mut(page_id)?
        .set("Annots", Object::Array(annots_arr));
    Ok(annot_id)
}

pub fn update_link(
    doc: &mut Document,
    page_idx: usize,
    link_object_id: ObjectId,
    new_rect: Option<[f64; 4]>,
    new_target: Option<LinkTarget>,
) -> Result<()> {
    let _ = page_id_at(doc, page_idx)?;
    let page_ids = crate::ops::page_ids(doc);
    let dict = doc
        .get_dictionary_mut(link_object_id)
        .map_err(|_| CoreError::ObjectNotFound(format!("{link_object_id:?}")))?;
    if let Some(r) = new_rect {
        dict.set(
            "Rect",
            Object::Array(r.iter().map(|&v| Object::Real(v)).collect()),
        );
    }
    if let Some(t) = new_target {
        dict.remove(b"A");
        dict.remove(b"Dest");
        apply_target_to_dict(dict, &t, &page_ids)?;
    }
    Ok(())
}

pub fn remove_link(doc: &mut Document, page_idx: usize, link_object_id: ObjectId) -> Result<bool> {
    let page_id = page_id_at(doc, page_idx)?;
    let existing = doc.get_dictionary(page_id)?.get(b"Annots").ok().cloned();
    let mut removed = false;
    match existing {
        Some(Object::Array(mut arr)) => {
            let before = arr.len();
            arr.retain(|o| o.as_reference().ok() != Some(link_object_id));
            removed = arr.len() != before;
            doc.get_dictionary_mut(page_id)?
                .set("Annots", Object::Array(arr));
        }
        Some(Object::Reference(arr_id)) => {
            if let Ok(Object::Array(arr)) = doc.get_object_mut(arr_id) {
                let before = arr.len();
                arr.retain(|o| o.as_reference().ok() != Some(link_object_id));
                removed = arr.len() != before;
            }
        }
        _ => {}
    }
    if removed {
        doc.objects.remove(&link_object_id);
    }
    Ok(removed)
}

fn apply_target_to_dict(dict: &mut Dictionary, target: &LinkTarget, page_ids: &[ObjectId]) -> Result<()> {
    match target {
        LinkTarget::Uri(uri) => {
            let mut action = Dictionary::new();
            action.set("Type", Object::Name(b"Action".to_vec()));
            action.set("S", Object::Name(b"URI".to_vec()));
            action.set("URI", Object::string_literal(uri.as_bytes()));
            dict.set("A", Object::Dictionary(action));
        }
        LinkTarget::GoToPage(target_page_idx) => {
            let target_id = page_ids
                .get(*target_page_idx)
                .copied()
                .ok_or(CoreError::PageOutOfRange(*target_page_idx, page_ids.len()))?;
            dict.set(
                "Dest",
                Object::Array(vec![Object::Reference(target_id), Object::Name(b"Fit".to_vec())]),
            );
        }
        LinkTarget::Other(raw) => {
            let mut action = Dictionary::new();
            action.set("Type", Object::Name(b"Action".to_vec()));
            action.set("S", Object::Name(b"URI".to_vec()));
            action.set("URI", Object::string_literal(raw.as_bytes()));
            dict.set("A", Object::Dictionary(action));
        }
    }
    Ok(())
}

fn resolve_page_annot_ids(doc: &Document, page_id: ObjectId) -> Vec<ObjectId> {
    let Ok(page) = doc.get_dictionary(page_id) else {
        return Vec::new();
    };
    let Ok(annots_obj) = page.get(b"Annots") else {
        return Vec::new();
    };
    let arr = match annots_obj {
        Object::Reference(id) => doc.get_object(*id).ok().and_then(|o| o.as_array().ok()),
        Object::Array(a) => Some(a),
        _ => None,
    };
    arr.map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
        .unwrap_or_default()
}

fn parse_link_target(doc: &Document, dict: &Dictionary, page_map: &[ObjectId]) -> LinkTarget {
    if let Ok(action_obj) = dict.get(b"A") {
        let action_dict = match action_obj {
            Object::Reference(id) => doc.get_dictionary(*id).ok(),
            Object::Dictionary(d) => Some(d),
            _ => None,
        };
        if let Some(ad) = action_dict {
            if let Ok(uri_obj) = ad.get(b"URI") {
                if let Some(uri) = decode_pdf_string(uri_obj) {
                    return LinkTarget::Uri(uri);
                }
            }
            if let Ok(dest) = ad.get(b"D") {
                if let Some(t) = parse_dest(dest, page_map) {
                    return t;
                }
            }
        }
    }
    if let Ok(dest) = dict.get(b"Dest") {
        if let Some(t) = parse_dest(dest, page_map) {
            return t;
        }
    }
    LinkTarget::Other("Unknown".to_string())
}

fn parse_dest(dest: &Object, page_map: &[ObjectId]) -> Option<LinkTarget> {
    if let Ok(arr) = dest.as_array() {
        if let Some(Object::Reference(pid)) = arr.first() {
            if let Some(idx) = page_map.iter().position(|id| id == pid) {
                return Some(LinkTarget::GoToPage(idx));
            }
        }
    }
    None
}
