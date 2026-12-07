use crate::error::{CoreError, Result};
use crate::mmap_doc::read_inherited_int;
use crate::ops::{page_id_at, page_ids, page_media_box, replace_page_content_stream};
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum PaperSize {
    A4,
    A3,
    A5,
    Letter,
    Legal,
    Tabloid,
    Custom { width_pt: f64, height_pt: f64 },
}

impl PaperSize {
    pub fn dimensions_pt(self) -> (f64, f64) {
        match self {
            PaperSize::A4 => (595.28, 841.89),
            PaperSize::A3 => (841.89, 1190.55),
            PaperSize::A5 => (419.53, 595.28),
            PaperSize::Letter => (612.0, 792.0),
            PaperSize::Legal => (612.0, 1008.0),
            PaperSize::Tabloid => (792.0, 1224.0),
            PaperSize::Custom {
                width_pt,
                height_pt,
            } => (width_pt.max(1.0), height_pt.max(1.0)),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Orientation {
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ResizeMode {
    Fit,
    FillCrop,
    Stretch,
    CenterKeepScale,
}

fn find_pages_root_id(doc: &Document) -> Result<ObjectId> {
    let catalog_id = doc
        .trailer
        .get(b"Root")?
        .as_reference()?;
    let catalog = doc.get_dictionary(catalog_id)?;
    Ok(catalog.get(b"Pages")?.as_reference()?)
}

/// Reorders, duplicates, or subsets pages according to `new_order` (0-based indices).
pub fn reorder_pages(doc: &mut Document, new_order: &[usize]) -> Result<()> {
    let current = page_ids(doc);
    let total = current.len();
    if new_order.is_empty() {
        return Err(CoreError::Operation("cannot reorder to 0 pages".into()));
    }

    let mut new_kids: Vec<ObjectId> = Vec::with_capacity(new_order.len());
    let mut seen = HashSet::new();

    for &idx in new_order {
        let orig_id = *current
            .get(idx)
            .ok_or(CoreError::PageOutOfRange(idx, total))?;
        if seen.insert(orig_id) {
            new_kids.push(orig_id);
        } else {
            // Duplicate page dictionary cleanly when an index appears multiple times
            let cloned_dict = doc.get_dictionary(orig_id)?.clone();
            let dup_id = doc.add_object(Object::Dictionary(cloned_dict));
            new_kids.push(dup_id);
        }
    }

    let pages_root_id = find_pages_root_id(doc)?;
    for &kid_id in &new_kids {
        if let Ok(dict) = doc.get_dictionary_mut(kid_id) {
            dict.set("Parent", Object::Reference(pages_root_id));
        }
    }
    let pages_dict = doc.get_dictionary_mut(pages_root_id)?;
    pages_dict.set(
        "Kids",
        Object::Array(new_kids.iter().map(|&id| Object::Reference(id)).collect()),
    );
    pages_dict.set("Count", Object::Integer(new_kids.len() as i64));
    Ok(())
}

pub fn delete_pages(doc: &mut Document, pages_to_delete: &[usize]) -> Result<()> {
    let total = page_ids(doc).len();
    let del: HashSet<usize> = pages_to_delete.iter().copied().collect();
    for &idx in &del {
        if idx >= total {
            return Err(CoreError::PageOutOfRange(idx, total));
        }
    }
    let kept: Vec<usize> = (0..total).filter(|i| !del.contains(i)).collect();
    if kept.is_empty() {
        return Err(CoreError::Operation(
            "cannot delete every page from a PDF document".into(),
        ));
    }
    reorder_pages(doc, &kept)
}

pub fn rotate_pages(doc: &mut Document, pages: &[usize], delta_degrees: i32) -> Result<()> {
    let ids = page_ids(doc);
    let total = ids.len();
    for &idx in pages {
        let page_id = *ids.get(idx).ok_or(CoreError::PageOutOfRange(idx, total))?;
        let current = read_inherited_int(doc, page_id, b"Rotate").unwrap_or(0) as i32;
        let next = (((current + delta_degrees) % 360) + 360) % 360;
        let snapped = ((next + 45) / 90 * 90) % 360;
        doc.get_dictionary_mut(page_id)?
            .set("Rotate", Object::Integer(snapped as i64));
    }
    Ok(())
}

pub fn set_orientation(doc: &mut Document, pages: &[usize], orientation: Orientation) -> Result<()> {
    let ids = page_ids(doc);
    let total = ids.len();
    for &idx in pages {
        let page_id = *ids.get(idx).ok_or(CoreError::PageOutOfRange(idx, total))?;
        let mb = page_media_box(doc, page_id);
        let w = (mb[2] - mb[0]).abs();
        let h = (mb[3] - mb[1]).abs();
        let rot = read_inherited_int(doc, page_id, b"Rotate").unwrap_or(0) as i32;
        let eff_landscape = if ((rot / 90) % 2) != 0 { w < h } else { w > h };
        let want_landscape = matches!(orientation, Orientation::Landscape);
        if eff_landscape != want_landscape {
            let next = ((rot + 90) % 360 + 360) % 360;
            doc.get_dictionary_mut(page_id)?
                .set("Rotate", Object::Integer(next as i64));
        }
    }
    Ok(())
}

pub fn resize_pages(
    doc: &mut Document,
    pages: &[usize],
    target_size: PaperSize,
    mode: ResizeMode,
) -> Result<()> {
    let (tw, th) = target_size.dimensions_pt();
    for &idx in pages {
        let page_id = page_id_at(doc, idx)?;
        let mb = page_media_box(doc, page_id);
        let sw = (mb[2] - mb[0]).abs().max(1.0);
        let sh = (mb[3] - mb[1]).abs().max(1.0);

        let (sx, sy) = match mode {
            ResizeMode::Fit => {
                let s = (tw / sw).min(th / sh);
                (s, s)
            }
            ResizeMode::FillCrop => {
                let s = (tw / sw).max(th / sh);
                (s, s)
            }
            ResizeMode::Stretch => (tw / sw, th / sh),
            ResizeMode::CenterKeepScale => (1.0, 1.0),
        };
        let tx = (tw - sw * sx) * 0.5 - mb[0] * sx;
        let ty = (th - sh * sy) * 0.5 - mb[1] * sy;

        let raw = doc
            .get_page_content_with_limit(page_id, 64 * 1024 * 1024)
            .unwrap_or_default();
        let existing_ops = if raw.is_empty() {
            Vec::new()
        } else {
            Content::decode(&raw).map(|c| c.operations).unwrap_or_default()
        };

        let mut new_ops = Vec::with_capacity(existing_ops.len() + 3);
        new_ops.push(Operation::new("q", vec![]));
        new_ops.push(Operation::new(
            "cm",
            vec![
                Object::Real(sx),
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(sy),
                Object::Real(tx),
                Object::Real(ty),
            ],
        ));
        new_ops.extend(existing_ops);
        new_ops.push(Operation::new("Q", vec![]));
        let encoded = Content { operations: new_ops }.encode()?;
        replace_page_content_stream(doc, page_id, encoded)?;

        let box_arr = Object::Array(vec![
            Object::Real(0.0),
            Object::Real(0.0),
            Object::Real(tw),
            Object::Real(th),
        ]);
        let dict = doc.get_dictionary_mut(page_id)?;
        dict.set("MediaBox", box_arr.clone());
        dict.set("CropBox", box_arr);
    }
    Ok(())
}

/// Extracts an ordered subset of pages into a fresh standalone `Document`.
pub fn extract_pages(doc: &Document, pages: &[usize]) -> Result<Document> {
    if pages.is_empty() {
        return Err(CoreError::Operation("no pages selected for extraction".into()));
    }
    let mut cloned = doc.clone();
    reorder_pages(&mut cloned, pages)?;
    cloned.prune_objects();
    Ok(cloned)
}
