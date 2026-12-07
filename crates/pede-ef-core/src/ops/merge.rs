use crate::error::{CoreError, Result};
use crate::ops::images::insert_images_as_pages;
use crate::ops::page_ids;
use crate::ops::pages::PaperSize;
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeSourceSpec {
    pub path: PathBuf,
    /// Optional 0-based page indices in exact desired order; `None` includes all pages in order.
    pub pages: Option<Vec<usize>>,
}

pub enum MergeInput<'a> {
    Path(MergeSourceSpec),
    Document {
        doc: &'a Document,
        pages: Option<Vec<usize>>,
    },
    ImageBytes {
        bytes: Vec<u8>,
        paper: Option<PaperSize>,
    },
}

/// Combines multiple PDFs in arbitrary file and page order into one clean `Document`.
/// Handles object ID renumbering, inherited resources/boxes, and avoids ID collisions.
pub fn merge_pdfs(inputs: &[MergeInput<'_>]) -> Result<Document> {
    if inputs.is_empty() {
        return Err(CoreError::Operation("at least one PDF input is required to merge".into()));
    }

    let mut out = Document::with_version("1.7");
    let pages_root_id = out.new_object_id();
    let catalog_id = out.new_object_id();

    let mut combined_page_ids: Vec<ObjectId> = Vec::new();

    for item in inputs {
        let loaded_owned;
        let (src_doc, selection) = match item {
            MergeInput::Path(spec) => {
                loaded_owned = Document::load(&spec.path)?;
                (&loaded_owned, spec.pages.as_deref())
            }
            MergeInput::Document { doc, pages } => (*doc, pages.as_deref()),
            MergeInput::ImageBytes { bytes, paper } => {
                let mut img_doc = Document::with_version("1.7");
                let pid = img_doc.new_object_id();
                let mut pages = Dictionary::new();
                pages.set("Type", Object::Name(b"Pages".to_vec()));
                pages.set("Kids", Object::Array(Vec::new()));
                pages.set("Count", Object::Integer(0));
                img_doc.objects.insert(pid, Object::Dictionary(pages));
                let mut cat = Dictionary::new();
                cat.set("Type", Object::Name(b"Catalog".to_vec()));
                cat.set("Pages", Object::Reference(pid));
                let cat_id = img_doc.add_object(Object::Dictionary(cat));
                img_doc.trailer.set("Root", Object::Reference(cat_id));
                insert_images_as_pages(&mut img_doc, std::slice::from_ref(bytes), 0, *paper)?;
                loaded_owned = img_doc;
                (&loaded_owned, None)
            }
        };

        let src_pages = page_ids(src_doc);
        let total = src_pages.len();
        let chosen_indices: Vec<usize> = match selection {
            Some(sel) => sel.to_vec(),
            None => (0..total).collect(),
        };

        // Copy reachable objects cleanly using a cloned Document renumbered above `out.max_id`
        let mut temp = src_doc.clone();
        // Materialize inherited MediaBox / Resources onto selected pages before detaching tree
        for &idx in &chosen_indices {
            let pid = *src_pages
                .get(idx)
                .ok_or(CoreError::PageOutOfRange(idx, total))?;
            let mb = crate::ops::page_media_box(src_doc, pid);
            let inherited_res = {
                let p = src_doc.get_dictionary(pid)?;
                if p.has(b"Resources") {
                    None
                } else {
                    crate::ops::read_inherited_resources(src_doc, pid)
                }
            };
            if let Ok(pdict) = temp.get_dictionary_mut(pid) {
                if !pdict.has(b"MediaBox") {
                    pdict.set(
                        "MediaBox",
                        Object::Array(mb.iter().map(|&v| Object::Real(v)).collect()),
                    );
                }
                if let Some(res) = inherited_res {
                    pdict.set("Resources", Object::Dictionary(res));
                }
            }
        }

        let start_id = out.max_id + 1;
        temp.renumber_objects_with(start_id);
        let renumbered_pages = page_ids(&temp);
        let id_map_max = temp.max_id;
        out.max_id = id_map_max;

        // Collect all objects needed by selected pages via BFS over object references
        let mut needed: HashMap<ObjectId, Object> = HashMap::new();
        let mut queue: Vec<ObjectId> = Vec::new();
        let mut ordered_selected_ids: Vec<ObjectId> = Vec::new();

        for &idx in &chosen_indices {
            let pid = renumbered_pages[idx];
            ordered_selected_ids.push(pid);
            queue.push(pid);
        }

        while let Some(oid) = queue.pop() {
            if needed.contains_key(&oid) {
                continue;
            }
            if let Ok(mut obj) = temp.get_object(oid).cloned() {
                if ordered_selected_ids.contains(&oid) {
                    if let Ok(d) = obj.as_dict_mut() {
                        d.set("Parent", Object::Reference(pages_root_id));
                    }
                }
                collect_references(&obj, &mut queue, oid);
                needed.insert(oid, obj);
            }
        }

        for (oid, obj) in needed {
            out.objects.insert(oid, obj);
        }

        for pid in ordered_selected_ids {
            // If same page index was selected twice from same source, clone its page dictionary
            if combined_page_ids.contains(&pid) {
                let dup_dict = out.get_dictionary(pid)?.clone();
                let dup_id = out.add_object(Object::Dictionary(dup_dict));
                combined_page_ids.push(dup_id);
            } else {
                combined_page_ids.push(pid);
            }
        }
    }

    let mut pages_dict = Dictionary::new();
    pages_dict.set("Type", Object::Name(b"Pages".to_vec()));
    pages_dict.set(
        "Kids",
        Object::Array(
            combined_page_ids
                .iter()
                .map(|&id| Object::Reference(id))
                .collect(),
        ),
    );
    pages_dict.set("Count", Object::Integer(combined_page_ids.len() as i64));
    out.objects
        .insert(pages_root_id, Object::Dictionary(pages_dict));

    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_root_id));
    out.objects.insert(catalog_id, Object::Dictionary(catalog));
    out.trailer.set("Root", Object::Reference(catalog_id));

    let mut rebuilt = BTreeMap::new();
    for (k, v) in out.objects {
        rebuilt.insert(k, v);
    }
    out.objects = rebuilt;
    Ok(out)
}

fn collect_references(obj: &Object, queue: &mut Vec<ObjectId>, self_id: ObjectId) {
    match obj {
        Object::Reference(id) => {
            if *id != self_id {
                queue.push(*id);
            }
        }
        Object::Array(arr) => {
            for item in arr {
                collect_references(item, queue, self_id);
            }
        }
        Object::Dictionary(dict) => {
            for (k, v) in dict.iter() {
                // Skip Parent links so we don't pull the old Pages tree root!
                if k == b"Parent" {
                    continue;
                }
                collect_references(v, queue, self_id);
            }
        }
        Object::Stream(stream) => {
            for (k, v) in stream.dict.iter() {
                if k == b"Parent" {
                    continue;
                }
                collect_references(v, queue, self_id);
            }
        }
        _ => {}
    }
}
