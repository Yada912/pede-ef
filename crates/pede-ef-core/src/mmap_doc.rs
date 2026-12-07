use crate::error::{CoreError, Result};
use lopdf::{Document, Object, ObjectId};
use memmap2::Mmap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum XrefKind {
    Table,
    Stream,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectLocation {
    Uncompressed { offset: usize, generation: u16 },
    Compressed { obj_stm_id: u32, index: usize },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSummary {
    pub page_index: usize,
    pub object_id: (u32, u16),
    pub media_box: [f64; 4],
    pub crop_box: Option<[f64; 4]>,
    pub rotation: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSummary {
    pub path: Option<String>,
    pub file_size_bytes: u64,
    pub page_count: usize,
    pub xref_kind: XrefKind,
    pub startxref_offset: usize,
    pub indexed_objects: usize,
    pub pdf_version: String,
}

/// Zero-copy memory-mapped handle for multi-gigabyte PDFs.
/// Keeps an OS mmap + lightweight structural index without inflating the entire file into heap.
pub struct PdfDocumentHandle {
    path: Option<PathBuf>,
    mmap: Option<Mmap>,
    owned_bytes: Option<Vec<u8>>,
    pub startxref_offset: usize,
    pub xref_kind: XrefKind,
    pub object_index: HashMap<ObjectId, ObjectLocation>,
    pub pages: Vec<PageSummary>,
    pub pdf_version: String,
    /// Optional mutated in-memory lopdf Document when edits are applied.
    pub working_doc: Option<Document>,
    pub dirty_objects: BTreeMap<ObjectId, Object>,
}

impl PdfDocumentHandle {
    pub fn open_mmap(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        // SAFETY: File is opened read-only; callers call `close_mmap()` before mutating source path.
        let mmap = unsafe { Mmap::map(&file)? };
        let mut handle = Self {
            path: Some(path.to_path_buf()),
            mmap: Some(mmap),
            owned_bytes: None,
            startxref_offset: 0,
            xref_kind: XrefKind::Unknown,
            object_index: HashMap::new(),
            pages: Vec::new(),
            pdf_version: "1.4".to_string(),
            working_doc: None,
            dirty_objects: BTreeMap::new(),
        };
        handle.build_lazy_index()?;
        Ok(handle)
    }

    pub fn from_bytes(bytes: Vec<u8>, path: Option<PathBuf>) -> Result<Self> {
        let mut handle = Self {
            path,
            mmap: None,
            owned_bytes: Some(bytes),
            startxref_offset: 0,
            xref_kind: XrefKind::Unknown,
            object_index: HashMap::new(),
            pages: Vec::new(),
            pdf_version: "1.4".to_string(),
            working_doc: None,
            dirty_objects: BTreeMap::new(),
        };
        handle.build_lazy_index()?;
        Ok(handle)
    }

    pub fn as_bytes(&self) -> &[u8] {
        if let Some(m) = &self.mmap {
            m.as_ref()
        } else if let Some(b) = &self.owned_bytes {
            b.as_slice()
        } else {
            &[]
        }
    }

    pub fn file_size(&self) -> u64 {
        self.as_bytes().len() as u64
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Windows mmap guard: drops the active file mapping so `path` can be safely replaced if needed.
    pub fn close_mmap(&mut self) {
        self.mmap.take();
    }

    pub fn reopen_mmap(&mut self) -> Result<()> {
        if self.mmap.is_none() {
            if let Some(p) = &self.path {
                let file = File::open(p)?;
                self.mmap = Some(unsafe { Mmap::map(&file)? });
            }
        }
        Ok(())
    }

    /// Scans backwards from EOF for `startxref` and parses header + lightweight XRef & page summary.
    fn build_lazy_index(&mut self) -> Result<()> {
        let mut parsed_ver: Option<String> = None;
        let mut parsed_startxref: usize = 0;
        let mut parsed_kind = XrefKind::Unknown;
        let mut parsed_entries: Vec<(ObjectId, ObjectLocation)> = Vec::new();

        {
            let data = self.as_bytes();
            if data.len() < 16 {
                return Err(CoreError::InvalidStructure("file too small to be a PDF".into()));
            }
            if let Some(pos) = find_subslice(&data[..data.len().min(1024)], b"%PDF-") {
                let ver_slice = &data[pos + 5..data.len().min(pos + 12)];
                let ver: String = ver_slice
                    .iter()
                    .take_while(|&&b| b != b'\r' && b != b'\n' && b != b' ')
                    .map(|&b| b as char)
                    .collect();
                if !ver.is_empty() {
                    parsed_ver = Some(ver);
                }
            }

            let tail_start = data.len().saturating_sub(4096);
            let tail = &data[tail_start..];
            if let Some(rel) = rfind_subslice(tail, b"startxref") {
                let after = &tail[rel + b"startxref".len()..];
                let s = String::from_utf8_lossy(after);
                if let Some(num_tok) = s.split_whitespace().next() {
                    if let Ok(offset) = num_tok.parse::<usize>() {
                        parsed_startxref = offset;
                    }
                }
            }

            if parsed_startxref < data.len() {
                let at = &data[parsed_startxref..data.len().min(parsed_startxref + 64)];
                let trimmed = String::from_utf8_lossy(at);
                let trimmed = trimmed.trim_start();
                if trimmed.starts_with("xref") {
                    parsed_kind = XrefKind::Table;
                    parse_classic_xref_offsets(data, parsed_startxref, &mut parsed_entries);
                } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    parsed_kind = XrefKind::Stream;
                }
            }
        }

        if let Some(ver) = parsed_ver {
            self.pdf_version = ver;
        }
        self.startxref_offset = parsed_startxref;
        self.xref_kind = parsed_kind;
        for (oid, loc) in parsed_entries {
            self.object_index.insert(oid, loc);
        }
        Ok(())
    }

    /// Returns raw uncompressed object slice when indexed from classic xref (`start..endobj`).
    pub fn raw_object_bytes(&self, id: ObjectId) -> Option<&[u8]> {
        let loc = self.object_index.get(&id)?;
        let ObjectLocation::Uncompressed { offset, .. } = *loc else {
            return None;
        };
        let data = self.as_bytes();
        if offset >= data.len() {
            return None;
        }
        let search_slice = &data[offset..data.len().min(offset + 64 * 1024 * 1024)];
        let end_rel = find_subslice(search_slice, b"endobj")?;
        Some(&search_slice[..end_rel + b"endobj".len()])
    }

    /// Loads or returns the mutable `lopdf::Document` for structural inspection & edits.
    /// Uses `Reader` over the memory-mapped slice (zero extra file read copy).
    pub fn ensure_loaded_doc(&mut self) -> Result<&mut Document> {
        if self.working_doc.is_none() {
            let doc = Document::load_mem(self.as_bytes())?;
            self.pages = summarize_pages(&doc);
            if self.object_index.is_empty() {
                for (&id, entry) in &doc.reference_table.entries {
                    if let lopdf::xref::XrefEntry::Normal { offset, generation } = entry {
                        self.object_index.insert(
                            (id, *generation),
                            ObjectLocation::Uncompressed {
                                offset: *offset as usize,
                                generation: *generation,
                            },
                        );
                    }
                }
            }
            if matches!(self.xref_kind, XrefKind::Unknown) {
                self.xref_kind = match doc.reference_table.cross_reference_type {
                    lopdf::xref::XrefType::CrossReferenceTable => XrefKind::Table,
                    lopdf::xref::XrefType::CrossReferenceStream => XrefKind::Stream,
                };
            }
            self.pdf_version = doc.version.clone();
            self.working_doc = Some(doc);
        }
        Ok(self.working_doc.as_mut().expect("just loaded"))
    }

    pub fn doc(&self) -> Option<&Document> {
        self.working_doc.as_ref()
    }

    pub fn doc_mut(&mut self) -> Option<&mut Document> {
        self.working_doc.as_mut()
    }

    pub fn refresh_pages(&mut self) {
        if let Some(doc) = &self.working_doc {
            self.pages = summarize_pages(doc);
        }
    }

    pub fn summary(&mut self) -> Result<DocumentSummary> {
        let file_size_bytes = self.file_size();
        let path_str = self.path.as_ref().map(|p| p.to_string_lossy().into_owned());
        self.ensure_loaded_doc()?;
        self.refresh_pages();
        Ok(DocumentSummary {
            path: path_str,
            file_size_bytes,
            page_count: self.pages.len(),
            xref_kind: self.xref_kind,
            startxref_offset: self.startxref_offset,
            indexed_objects: self.object_index.len().max(
                self.working_doc
                    .as_ref()
                    .map(|d| d.objects.len())
                    .unwrap_or(0),
            ),
            pdf_version: self.pdf_version.clone(),
        })
    }
}

pub fn summarize_pages(doc: &Document) -> Vec<PageSummary> {
    let pages = doc.get_pages();
    let mut result = Vec::with_capacity(pages.len());
    for (idx, (_page_num, page_id)) in pages.into_iter().enumerate() {
        let media_box = read_inherited_box(doc, page_id, b"MediaBox")
            .unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let crop_box = read_inherited_box(doc, page_id, b"CropBox");
        let rotation = read_inherited_int(doc, page_id, b"Rotate").unwrap_or(0) as i32;
        result.push(PageSummary {
            page_index: idx,
            object_id: page_id,
            media_box,
            crop_box,
            rotation: ((rotation % 360) + 360) % 360,
        });
    }
    result
}

pub fn read_inherited_box(doc: &Document, mut obj_id: ObjectId, key: &[u8]) -> Option<[f64; 4]> {
    for _ in 0..16 {
        let dict = doc.get_dictionary(obj_id).ok()?;
        if let Ok(obj) = dict.get(key) {
            let resolved = match obj {
                Object::Reference(r) => doc.get_object(*r).ok()?,
                other => other,
            };
            if let Ok(arr) = resolved.as_array() {
                if arr.len() >= 4 {
                    let mut out = [0.0; 4];
                    for (i, item) in arr.iter().take(4).enumerate() {
                        out[i] = obj_to_f64(item)?;
                    }
                    return Some(out);
                }
            }
        }
        let parent_ref = dict.get(b"Parent").ok()?.as_reference().ok()?;
        obj_id = parent_ref;
    }
    None
}

pub fn read_inherited_int(doc: &Document, mut obj_id: ObjectId, key: &[u8]) -> Option<i64> {
    for _ in 0..16 {
        let dict = doc.get_dictionary(obj_id).ok()?;
        if let Ok(obj) = dict.get(key) {
            if let Ok(v) = obj.as_i64() {
                return Some(v);
            }
        }
        let parent_ref = dict.get(b"Parent").ok()?.as_reference().ok()?;
        obj_id = parent_ref;
    }
    None
}

pub fn obj_to_f64(obj: &Object) -> Option<f64> {
    match obj {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(f) => Some(*f as f64),
        _ => None,
    }
}

fn parse_classic_xref_offsets(
    data: &[u8],
    offset: usize,
    out: &mut Vec<(ObjectId, ObjectLocation)>,
) {
    if offset >= data.len() {
        return;
    }
    let end = data.len().min(offset + 32 * 1024 * 1024);
    let slice = &data[offset..end];
    let stop = find_subslice(slice, b"trailer").unwrap_or(slice.len());
    let text = String::from_utf8_lossy(&slice[..stop]);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    if !first.trim_start().starts_with("xref") {
        return;
    }
    let mut cur_id = 0u32;
    let mut remaining = 0u32;
    for line in lines {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let parts: Vec<&str> = l.split_whitespace().collect();
        if remaining == 0 && parts.len() == 2 {
            if let (Ok(start), Ok(count)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                cur_id = start;
                remaining = count;
            }
        } else if remaining > 0 && parts.len() >= 3 {
            if parts[2] == "n" {
                if let (Ok(off), Ok(gen_num)) = (parts[0].parse::<usize>(), parts[1].parse::<u16>()) {
                    out.push((
                        (cur_id, gen_num),
                        ObjectLocation::Uncompressed {
                            offset: off,
                            generation: gen_num,
                        },
                    ));
                }
            }
            cur_id = cur_id.saturating_add(1);
            remaining -= 1;
        }
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn rfind_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).rposition(|w| w == needle)
}
