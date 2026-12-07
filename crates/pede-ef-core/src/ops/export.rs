use crate::error::Result;
use crate::mmap_doc::PdfDocumentHandle;
use crate::project::atomic_write;
use lopdf::{Dictionary, Document, Object, ObjectId, Writer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ExportMode {
    /// Preserves 100% of original PDF bytes untouched and appends a PDF Incremental Update
    /// containing only modified/added objects + `/Prev` xref + trailer.
    OriginalContextIncremental,
    /// Re-serializes a clean compacted PDF pruning unreferenced objects.
    CleanRepack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportStats {
    pub mode: ExportMode,
    pub output_path: String,
    pub bytes_written: u64,
    pub incremental_delta_bytes: Option<u64>,
}

pub fn export_document(
    handle: &mut PdfDocumentHandle,
    out_path: &Path,
    mode: ExportMode,
) -> Result<ExportStats> {
    let exporting_onto_source = handle
        .path()
        .is_some_and(|p| paths_equal(p, out_path));

    let result = match mode {
        ExportMode::CleanRepack => {
            let doc = handle.ensure_loaded_doc()?;
            let mut buf = Vec::new();
            doc.save_to(&mut buf)?;
            if exporting_onto_source {
                handle.close_mmap();
            }
            atomic_write(out_path, &buf)?;
            ExportStats {
                mode,
                output_path: out_path.to_string_lossy().into_owned(),
                bytes_written: buf.len() as u64,
                incremental_delta_bytes: None,
            }
        }
        ExportMode::OriginalContextIncremental => {
            // Ensure working_doc exists and grab baseline bytes if present
            let has_orig = handle.as_bytes().len() > 16 && handle.startxref_offset > 0;
            if !has_orig {
                let doc = handle.ensure_loaded_doc()?;
                let mut buf = Vec::new();
                doc.save_to(&mut buf)?;
                if exporting_onto_source {
                    handle.close_mmap();
                }
                atomic_write(out_path, &buf)?;
                return Ok(ExportStats {
                    mode: ExportMode::CleanRepack,
                    output_path: out_path.to_string_lossy().into_owned(),
                    bytes_written: buf.len() as u64,
                    incremental_delta_bytes: None,
                });
            }

            // Compute changed & new objects compared to original loaded snapshot (zero full copy of original streams!)
            let orig_bytes_len = handle.as_bytes().len();
            let orig_startxref = handle.startxref_offset;
            let orig_doc = Document::load_mem(handle.as_bytes())?;
            let modified_doc = handle.ensure_loaded_doc()?.clone();

            let delta = build_incremental_delta(&orig_doc, &modified_doc, orig_bytes_len, orig_startxref)?;

            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            let file_name = out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("export.pdf");
            let tmp_path = out_path
                .with_file_name(format!(".{file_name}.{}.pedeef.tmp", std::process::id()));

            {
                let tmp_file = File::create(&tmp_path)?;
                let mut writer = BufWriter::with_capacity(4 * 1024 * 1024, tmp_file);
                // Copy original memory-mapped bytes directly in chunks (bounded RAM even for multi-GB files!)
                writer.write_all(handle.as_bytes())?;
                writer.write_all(&delta)?;
                writer.flush()?;
                writer.get_ref().sync_all()?;
            }

            if exporting_onto_source {
                handle.close_mmap();
            }
            if out_path.exists() {
                let _ = fs::remove_file(out_path);
            }
            fs::rename(&tmp_path, out_path)?;

            ExportStats {
                mode,
                output_path: out_path.to_string_lossy().into_owned(),
                bytes_written: (orig_bytes_len + delta.len()) as u64,
                incremental_delta_bytes: Some(delta.len() as u64),
            }
        }
    };

    if exporting_onto_source {
        let _ = handle.reopen_mmap();
    }
    Ok(result)
}

pub fn save_document_to_bytes(doc: &mut Document) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    doc.save_to(&mut buf)?;
    Ok(buf)
}

fn build_incremental_delta(
    orig: &Document,
    modified: &Document,
    orig_len: usize,
    orig_startxref: usize,
) -> Result<Vec<u8>> {
    use lopdf::xref::XrefType;
    let mut changed: BTreeMap<ObjectId, &Object> = BTreeMap::new();
    for (id, obj) in &modified.objects {
        let is_changed = match orig.objects.get(id) {
            Some(old) => old != obj,
            None => true,
        };
        if is_changed {
            changed.insert(*id, obj);
        }
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"\n");

    let mut offsets: BTreeMap<ObjectId, usize> = BTreeMap::new();
    for (&id, obj) in &changed {
        let obj_offset = orig_len + out.len();
        offsets.insert(id, obj_offset);
        write!(out, "{} {} obj\n", id.0, id.1)?;
        Writer::write_object(&mut out, obj)?;
        out.extend_from_slice(b"\nendobj\n");
    }

    let use_xref_stream = matches!(
        orig.reference_table.cross_reference_type,
        XrefType::CrossReferenceStream
    );
    let max_id = modified.max_id.max(orig.max_id) + if use_xref_stream { 2 } else { 1 };

    let mut trailer = Dictionary::new();
    for (k, v) in modified.trailer.iter() {
        if k != b"Prev" && k != b"XRefStm" && k != b"W" && k != b"Index" && k != b"Length" {
            trailer.set(k.clone(), v.clone());
        }
    }
    trailer.set("Size", Object::Integer(max_id as i64));
    if orig_startxref > 0 {
        trailer.set("Prev", Object::Integer(orig_startxref as i64));
    }

    if use_xref_stream {
        let xref_id = (max_id - 1, 0u16);
        let xref_offset = orig_len + out.len();
        offsets.insert(xref_id, xref_offset);

        // Build contiguous Index pairs and 8-byte [1, u64be(offset), u16be(gen)] -> W [1, 8, 2]
        let mut index_arr: Vec<Object> = Vec::new();
        let mut raw_entries: Vec<u8> = Vec::new();
        let ids: Vec<ObjectId> = offsets.keys().copied().collect();
        let mut i = 0;
        while i < ids.len() {
            let start = ids[i].0;
            let mut count = 1u32;
            while i + (count as usize) < ids.len() && ids[i + (count as usize)].0 == start + count {
                count += 1;
            }
            index_arr.push(Object::Integer(start as i64));
            index_arr.push(Object::Integer(count as i64));
            for j in 0..count as usize {
                let oid = ids[i + j];
                let off = offsets[&oid] as u64;
                raw_entries.push(1u8);
                raw_entries.extend_from_slice(&off.to_be_bytes());
                raw_entries.extend_from_slice(&oid.1.to_be_bytes());
            }
            i += count as usize;
        }

        trailer.set("Type", Object::Name(b"XRef".to_vec()));
        trailer.set("W", Object::Array(vec![Object::Integer(1), Object::Integer(8), Object::Integer(2)]));
        trailer.set("Index", Object::Array(index_arr));
        trailer.set("Length", Object::Integer(raw_entries.len() as i64));

        let xref_stream = lopdf::Stream::new(trailer, raw_entries);
        write!(out, "{} {} obj\n", xref_id.0, xref_id.1)?;
        Writer::write_object(&mut out, &Object::Stream(xref_stream))?;
        out.extend_from_slice(b"\nendobj\n");
        write!(out, "startxref\n{xref_offset}\n%%EOF\n")?;
    } else {
        let xref_offset = orig_len + out.len();
        out.extend_from_slice(b"xref\n");

        let ids: Vec<ObjectId> = offsets.keys().copied().collect();
        let mut i = 0;
        while i < ids.len() {
            let start = ids[i].0;
            let mut count = 1u32;
            while i + (count as usize) < ids.len() && ids[i + (count as usize)].0 == start + count {
                count += 1;
            }
            writeln!(out, "{start} {count}")?;
            for j in 0..count as usize {
                let oid = ids[i + j];
                let off = offsets[&oid];
                writeln!(out, "{:010} {:05} n ", off, oid.1)?;
            }
            i += count as usize;
        }

        out.extend_from_slice(b"trailer\n");
        Writer::write_object(&mut out, &Object::Dictionary(trailer))?;
        write!(out, "\nstartxref\n{xref_offset}\n%%EOF\n")?;
    }

    Ok(out)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}
