use crate::error::{CoreError, Result};
use crate::ops::page_ids;
use crate::project::atomic_write;
use image::{ImageBuffer, Rgba};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfFontInfo {
    pub resource_name: String,
    pub base_font: String,
    pub clean_name: String,
    pub is_subset: bool,
    pub subtype: String,
    pub encoding: String,
    pub embedded_stream_id: Option<(u32, u16)>,
    pub embedded_extension: Option<String>,
    pub extractable_format: Option<String>,
    pub glyph_count: usize,
    pub latin_coverage_pct: f32,
    pub complete_languages: Vec<String>,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_serif: bool,
    pub is_monospace: bool,
    pub sample_text: String,
    #[serde(default)]
    pub used_pages: Vec<usize>,
    #[serde(default)]
    pub available_chars: Vec<char>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontSetArtifact {
    pub clean_name: String,
    pub base_font: String,
    pub embedded_font_file: Option<String>,
    pub specimen_svg: String,
    pub specimen_png: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontSetReport {
    pub output_dir: String,
    pub fonts: Vec<PdfFontInfo>,
    pub artifacts: Vec<FontSetArtifact>,
    pub handoff_html: String,
    pub manifest_json: String,
}

pub fn inspect_fonts(doc: &Document, page_filter: Option<usize>) -> Result<Vec<PdfFontInfo>> {
    let all_pages = page_ids(doc);
    let target_pages: Vec<(usize, ObjectId)> = match page_filter {
        Some(idx) => vec![(idx, crate::ops::page_id_at(doc, idx)?)],
        None => all_pages.into_iter().enumerate().collect(),
    };

    let mut by_key: BTreeMap<String, PdfFontInfo> = BTreeMap::new();

    for (page_idx, pid) in target_pages {
        let page_samples = collect_page_font_samples(doc, pid);
        for res in crate::ops::collect_page_resource_dicts(doc, pid) {
            let font_dict = match res.get(b"Font") {
                Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
                Ok(Object::Dictionary(d)) => Some(d),
                _ => None,
            };
            let Some(fonts) = font_dict else {
                continue;
            };

            for (res_name_bytes, font_ref) in fonts.iter() {
                let res_name = String::from_utf8_lossy(res_name_bytes).into_owned();
                let fdict = match font_ref {
                    Object::Reference(id) => doc.get_dictionary(*id).ok(),
                    Object::Dictionary(d) => Some(d),
                    _ => None,
                };
                let Some(fdict) = fdict else {
                    continue;
                };

                let base_font = fdict
                    .get(b"BaseFont")
                    .ok()
                    .and_then(|o| o.as_name().ok())
                    .map(|n| String::from_utf8_lossy(n).into_owned())
                    .unwrap_or_else(|| res_name.clone());

                let (clean_name, is_subset) = strip_subset_prefix(&base_font);
                let subtype = fdict
                    .get(b"Subtype")
                    .ok()
                    .and_then(|o| o.as_name().ok())
                    .map(|n| String::from_utf8_lossy(n).into_owned())
                    .unwrap_or_else(|| "Unknown".into());
                let encoding = fdict
                    .get(b"Encoding")
                    .ok()
                    .and_then(|o| o.as_name().ok())
                    .map(|n| String::from_utf8_lossy(n).into_owned())
                    .unwrap_or_else(|| "BuiltIn".into());

                let (embedded_stream_id, embedded_extension, flags) =
                    resolve_font_descriptor(doc, fdict);

                let (charset, extractable_format) =
                    analyze_font_charset_and_format(doc, fdict, embedded_stream_id, &embedded_extension);
                let (complete_languages, latin_coverage_pct) = evaluate_keyboard_languages(&charset);
                let glyph_count = charset.len();

                let lower = clean_name.to_lowercase();
                let is_bold = lower.contains("bold") || lower.contains("black") || (flags & (1 << 18)) != 0;
                let is_italic = lower.contains("italic") || lower.contains("oblique") || (flags & (1 << 6)) != 0;
                let is_serif = (flags & (1 << 1)) != 0 || lower.contains("serif") || lower.contains("times") || lower.contains("garamond");
                let is_monospace = (flags & (1 << 0)) != 0 || lower.contains("mono") || lower.contains("courier") || lower.contains("consolas");

                let sample = page_samples.get(&res_name).cloned().unwrap_or_default();
                let mut chars_vec: Vec<char> = charset.iter().copied().collect();
                if chars_vec.is_empty() {
                    chars_vec.extend(' '..='~');
                }
                let entry = by_key.entry(base_font.clone()).or_insert_with(|| PdfFontInfo {
                    resource_name: res_name,
                    base_font,
                    clean_name,
                    is_subset,
                    subtype,
                    encoding,
                    embedded_stream_id,
                    embedded_extension,
                    extractable_format,
                    glyph_count,
                    latin_coverage_pct,
                    complete_languages,
                    is_bold,
                    is_italic,
                    is_serif,
                    is_monospace,
                    sample_text: String::new(),
                    used_pages: Vec::new(),
                    available_chars: chars_vec.clone(),
                });
                if !entry.used_pages.contains(&page_idx) {
                    entry.used_pages.push(page_idx);
                }
                for ch in chars_vec {
                    if entry.available_chars.len() < 512 && !entry.available_chars.contains(&ch) {
                        entry.available_chars.push(ch);
                    }
                }
                if entry.sample_text.len() < 160 && !sample.is_empty() {
                    if !entry.sample_text.is_empty() {
                        entry.sample_text.push(' ');
                    }
                    entry.sample_text.push_str(&sample);
                }
            }
        }
    }

    Ok(by_key.into_values().collect())
}

/// Extracts an embedded SFNT font binary (`.ttf` / `.otf` or raw embedded stream).
pub fn extract_font_binary(doc: &Document, font: &PdfFontInfo) -> Result<(Vec<u8>, &'static str)> {
    let sid = font
        .embedded_stream_id
        .ok_or_else(|| CoreError::ObjectNotFound(format!("font '{}' is not embedded", font.base_font)))?;
    let stream = doc.get_object(sid)?.as_stream()?;
    let raw = stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone());
    let ext = match detect_sfnt_extension(&raw) {
        Some(e) => e,
        None => match font.embedded_extension.as_deref() {
            Some("ttf") => "ttf",
            Some("otf") => "otf",
            Some("pfb") => "pfb",
            _ => "bin",
        },
    };
    Ok((raw, ext))
}

/// Returns the set of characters backed by existing glyphs in a page's font resource, if inspectable.
pub fn font_glyph_charset(doc: &Document, page_id: ObjectId, res_name: &str) -> Option<BTreeSet<char>> {
    for res in crate::ops::collect_page_resource_dicts(doc, page_id) {
        let font_dict = match res.get(b"Font") {
            Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
            Ok(Object::Dictionary(d)) => Some(d),
            _ => None,
        };
        let Some(fonts) = font_dict else { continue };
        let Ok(fobj) = fonts.get(res_name.as_bytes()) else { continue };
        let fdict = match fobj {
            Object::Reference(id) => doc.get_dictionary(*id).ok(),
            Object::Dictionary(d) => Some(d),
            _ => None,
        };
        let Some(fdict) = fdict else { continue };
        let (sid, ext, _) = resolve_font_descriptor(doc, fdict);
        let (chars, _) = analyze_font_charset_and_format(doc, fdict, sid, &ext);
        if !chars.is_empty() {
            return Some(chars);
        }
    }
    None
}

/// Filters `text` so every character exists in `allowed`, replacing missing letters with `' '`.
pub fn filter_text_to_existing_glyphs(text: &str, allowed: &BTreeSet<char>) -> (String, Vec<char>) {
    let mut out = String::with_capacity(text.len());
    let mut missing = Vec::new();
    for ch in text.chars() {
        if ch == ' ' || ch == '\n' || ch == '\r' || ch == '\t' || allowed.contains(&ch) {
            out.push(ch);
        } else {
            out.push(' ');
            if !missing.contains(&ch) {
                missing.push(ch);
            }
        }
    }
    (out, missing)
}

pub fn detect_sfnt_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 12 {
        return None;
    }
    match &bytes[0..4] {
        [0x00, 0x01, 0x00, 0x00] | b"true" | b"typ1" => Some("ttf"),
        b"OTTO" => Some("otf"),
        _ => None,
    }
}

/// Parses TrueType/OpenType `cmap` table (Format 4 & Format 12) directly from SFNT font bytes.
pub fn parse_sfnt_cmap_codepoints(bytes: &[u8]) -> Option<BTreeSet<char>> {
    if bytes.len() < 12 || detect_sfnt_extension(bytes).is_none() {
        return None;
    }
    let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
    if bytes.len() < 12 + num_tables * 16 {
        return None;
    }

    let mut cmap_offset = None;
    for i in 0..num_tables {
        let rec = 12 + i * 16;
        if &bytes[rec..rec + 4] == b"cmap" {
            let off = u32::from_be_bytes([bytes[rec + 8], bytes[rec + 9], bytes[rec + 10], bytes[rec + 11]]) as usize;
            if off + 4 <= bytes.len() {
                cmap_offset = Some(off);
            }
            break;
        }
    }
    let cmap_off = cmap_offset?;
    let sub_count = u16::from_be_bytes([bytes[cmap_off + 2], bytes[cmap_off + 3]]) as usize;
    if cmap_off + 4 + sub_count * 8 > bytes.len() {
        return None;
    }

    let mut chars = BTreeSet::new();
    for i in 0..sub_count {
        let rec = cmap_off + 4 + i * 8;
        let platform = u16::from_be_bytes([bytes[rec], bytes[rec + 1]]);
        let encoding = u16::from_be_bytes([bytes[rec + 2], bytes[rec + 3]]);
        let rel = u32::from_be_bytes([bytes[rec + 4], bytes[rec + 5], bytes[rec + 6], bytes[rec + 7]]) as usize;
        let sub_off = cmap_off + rel;
        if sub_off + 4 > bytes.len() {
            continue;
        }
        // Prefer Unicode (platform 0) or Windows Unicode (platform 3, enc 1/10)
        if platform != 0 && !(platform == 3 && (encoding == 1 || encoding == 10)) {
            continue;
        }
        let format = u16::from_be_bytes([bytes[sub_off], bytes[sub_off + 1]]);
        match format {
            4 => parse_cmap_format4(bytes, sub_off, &mut chars),
            12 => parse_cmap_format12(bytes, sub_off, &mut chars),
            _ => {}
        }
    }

    Some(chars)
}

fn parse_cmap_format4(bytes: &[u8], off: usize, out: &mut BTreeSet<char>) {
    if off + 14 > bytes.len() {
        return;
    }
    let seg_count_x2 = u16::from_be_bytes([bytes[off + 6], bytes[off + 7]]) as usize;
    let seg_count = seg_count_x2 / 2;
    let end_codes_off = off + 14;
    let start_codes_off = end_codes_off + seg_count * 2 + 2;
    let id_deltas_off = start_codes_off + seg_count * 2;
    let id_range_off = id_deltas_off + seg_count * 2;
    if id_range_off + seg_count * 2 > bytes.len() {
        return;
    }

    for i in 0..seg_count {
        let end_c = u16::from_be_bytes([bytes[end_codes_off + i * 2], bytes[end_codes_off + i * 2 + 1]]);
        let start_c = u16::from_be_bytes([bytes[start_codes_off + i * 2], bytes[start_codes_off + i * 2 + 1]]);
        if start_c == 0xFFFF && end_c == 0xFFFF {
            break;
        }
        let id_delta = i16::from_be_bytes([bytes[id_deltas_off + i * 2], bytes[id_deltas_off + i * 2 + 1]]);
        let range_val = u16::from_be_bytes([bytes[id_range_off + i * 2], bytes[id_range_off + i * 2 + 1]]);

        for cp in start_c..=end_c {
            let glyph_id = if range_val == 0 {
                (cp as i32 + id_delta as i32) as u16
            } else {
                let glyph_idx_off = id_range_off + i * 2 + (range_val as usize) + ((cp - start_c) as usize) * 2;
                if glyph_idx_off + 2 > bytes.len() {
                    0
                } else {
                    let g = u16::from_be_bytes([bytes[glyph_idx_off], bytes[glyph_idx_off + 1]]);
                    if g == 0 { 0 } else { (g as i32 + id_delta as i32) as u16 }
                }
            };
            if glyph_id != 0 {
                if let Some(ch) = char::from_u32(cp as u32) {
                    out.insert(ch);
                }
            }
        }
    }
}

fn parse_cmap_format12(bytes: &[u8], off: usize, out: &mut BTreeSet<char>) {
    if off + 16 > bytes.len() {
        return;
    }
    let num_groups = u32::from_be_bytes([bytes[off + 12], bytes[off + 13], bytes[off + 14], bytes[off + 15]]) as usize;
    let groups_off = off + 16;
    if groups_off + num_groups * 12 > bytes.len() {
        return;
    }
    for i in 0..num_groups {
        let g = groups_off + i * 12;
        let start = u32::from_be_bytes([bytes[g], bytes[g + 1], bytes[g + 2], bytes[g + 3]]);
        let end = u32::from_be_bytes([bytes[g + 4], bytes[g + 5], bytes[g + 6], bytes[g + 7]]);
        // Cap runaway malformed ranges
        let capped_end = end.min(start.saturating_add(65536)).min(0x10FFFF);
        for cp in start..=capped_end {
            if let Some(ch) = char::from_u32(cp) {
                out.insert(ch);
            }
        }
    }
}

/// Parses PDF `/ToUnicode` CMap `beginbfchar`/`beginbfrange` mappings into decoded `char`s.
pub fn parse_tounicode_chars(bytes: &[u8]) -> BTreeSet<char> {
    let mut out = BTreeSet::new();
    let text = String::from_utf8_lossy(bytes);
    let mut mode = 0u8; // 1 = bfchar, 2 = bfrange
    let mut buf: Vec<String> = Vec::new();

    for tok in text.split_whitespace() {
        match tok {
            "beginbfchar" => {
                mode = 1;
                buf.clear();
            }
            "endbfchar" => mode = 0,
            "beginbfrange" => {
                mode = 2;
                buf.clear();
            }
            "endbfrange" => mode = 0,
            _ if mode == 1 => {
                if let Some(hex_str) = tok.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
                    buf.push(hex_str.to_string());
                    if buf.len() == 2 {
                        push_utf16_hex_chars(&buf[1], &mut out);
                        buf.clear();
                    }
                }
            }
            _ if mode == 2 => {
                if let Some(hex_str) = tok.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
                    buf.push(hex_str.to_string());
                    if buf.len() == 3 {
                        if let (Ok(s), Ok(e)) = (
                            u32::from_str_radix(&buf[0], 16),
                            u32::from_str_radix(&buf[1], 16),
                        ) {
                            if let Ok(dst_start) = u32::from_str_radix(&buf[2], 16) {
                                let count = e.saturating_sub(s).min(1024);
                                for d in 0..=count {
                                    if let Some(ch) = char::from_u32(dst_start + d) {
                                        out.insert(ch);
                                    }
                                }
                            }
                        }
                        buf.clear();
                    }
                } else if tok.starts_with('[') || tok.ends_with(']') {
                    buf.clear();
                }
            }
            _ => {}
        }
    }
    out
}

fn push_utf16_hex_chars(hex: &str, out: &mut BTreeSet<char>) {
    let clean = hex.trim();
    if clean.len() % 4 == 0 && !clean.is_empty() {
        let mut units = Vec::new();
        for chunk in clean.as_bytes().chunks(4) {
            if let Ok(s) = std::str::from_utf8(chunk) {
                if let Ok(u) = u16::from_str_radix(s, 16) {
                    units.push(u);
                }
            }
        }
        for ch in std::char::decode_utf16(units).flatten() {
            out.insert(ch);
        }
    } else if let Ok(cp) = u32::from_str_radix(clean, 16) {
        if let Some(ch) = char::from_u32(cp) {
            out.insert(ch);
        }
    }
}

pub fn evaluate_keyboard_languages(chars: &BTreeSet<char>) -> (Vec<String>, f32) {
    let mut langs = Vec::new();
    let latin_basic: Vec<char> = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
    let latin_hits = latin_basic.iter().filter(|c| chars.contains(c)).count();
    let latin_pct = (latin_hits as f32 / latin_basic.len() as f32) * 100.0;

    if latin_hits == latin_basic.len() {
        langs.push("Latin Basic (EN/ID)".into());
        let eu_extra = "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÑÒÓÔÕÖØÙÚÛÜÝßàáâãäåæçèéêëìíîïñòóôõöøùúûüýÿ";
        if eu_extra.chars().all(|c| chars.contains(&c)) {
            langs.push("Latin Extended (EU)".into());
        }
    }

    let cyrillic_ok = ('А'..='Я').chain('а'..='я').all(|c| chars.contains(&c));
    if cyrillic_ok {
        langs.push("Cyrillic (RU)".into());
    }
    let greek_ok = ('Α'..='Ω')
        .filter(|&c| c != '\u{03A2}')
        .chain('α'..='ω')
        .all(|c| chars.contains(&c));
    if greek_ok {
        langs.push("Greek".into());
    }
    let arabic_ok = ('\u{0627}'..='\u{064A}').all(|c| chars.contains(&c));
    if arabic_ok {
        langs.push("Arabic".into());
    }
    let hiragana_ok = ('\u{3042}'..='\u{3093}')
        .step_by(2)
        .all(|c| chars.contains(&c));
    if hiragana_ok {
        langs.push("Japanese Kana".into());
    }

    (langs, latin_pct)
}

fn analyze_font_charset_and_format(
    doc: &Document,
    fdict: &Dictionary,
    embedded_id: Option<ObjectId>,
    embedded_ext: &Option<String>,
) -> (BTreeSet<char>, Option<String>) {
    let mut chars = BTreeSet::new();
    let mut sfnt_ext = None;

    if let Some(sid) = embedded_id {
        if let Ok(Object::Stream(stream)) = doc.get_object(sid) {
            let raw = stream
                .decompressed_content()
                .unwrap_or_else(|_| stream.content.clone());
            sfnt_ext = detect_sfnt_extension(&raw).map(str::to_string);
            if let Some(cmap_chars) = parse_sfnt_cmap_codepoints(&raw) {
                chars.extend(cmap_chars);
            }
        }
    }

    if let Ok(Object::Reference(tu_id)) = fdict.get(b"ToUnicode") {
        if let Ok(Object::Stream(tu_stream)) = doc.get_object(*tu_id) {
            let raw = tu_stream
                .decompressed_content()
                .unwrap_or_else(|_| tu_stream.content.clone());
            chars.extend(parse_tounicode_chars(&raw));
        }
    }

    // Standard built-in WinAnsi / Type1 fonts support ASCII printable chars when not subsetted
    let base = fdict
        .get(b"BaseFont")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_default();
    if chars.is_empty() && embedded_id.is_none() && !base.contains('+') {
        for c in 0x20u8..=0x7Eu8 {
            chars.insert(c as char);
        }
    }

    let extractable = sfnt_ext.or_else(|| embedded_ext.clone());
    (chars, extractable)
}

/// Generates an easy Font Searcher Handoff Pack:
/// - Extracts embedded font binaries (`.ttf`/`.otf`/`.cff`) into `out_dir/embedded/`
/// - Generates clean high-contrast specimen SVGs & PNGs per font ready for WhatTheFont / FontSquirrel Matcherator / Identifont
/// - Writes `font_manifest.json` and `font_searcher_handoff.html`
pub fn generate_font_set_package(
    doc: &Document,
    out_dir: &Path,
    page_filter: Option<usize>,
) -> Result<FontSetReport> {
    let embedded_dir = out_dir.join("embedded");
    let specimens_dir = out_dir.join("specimens");
    fs::create_dir_all(&embedded_dir)?;
    fs::create_dir_all(&specimens_dir)?;

    let fonts = inspect_fonts(doc, page_filter)?;
    let mut artifacts = Vec::new();
    let mut used_slugs = BTreeSet::new();

    for (idx, font) in fonts.iter().enumerate() {
        let mut slug = sanitize_slug(&font.clean_name);
        if slug.is_empty() || !used_slugs.insert(slug.clone()) {
            slug = format!("{}_{}", if slug.is_empty() { "font" } else { &slug }, idx + 1);
            used_slugs.insert(slug.clone());
        }

        let mut embedded_font_file = None;
        if let Ok((raw, ext)) = extract_font_binary(doc, font) {
            let out_file = embedded_dir.join(format!("{slug}.{ext}"));
            atomic_write(&out_file, &raw)?;
            embedded_font_file = Some(out_file.to_string_lossy().into_owned());
        }

        let specimen_text = build_specimen_string(&font.sample_text);
        let svg = build_specimen_svg(font, &specimen_text);
        let svg_path = specimens_dir.join(format!("specimen_{slug}.svg"));
        atomic_write(&svg_path, svg.as_bytes())?;

        let png_path = specimens_dir.join(format!("specimen_{slug}.png"));
        render_high_contrast_specimen_png(&png_path, font, &specimen_text)?;

        artifacts.push(FontSetArtifact {
            clean_name: font.clean_name.clone(),
            base_font: font.base_font.clone(),
            embedded_font_file,
            specimen_svg: svg_path.to_string_lossy().into_owned(),
            specimen_png: png_path.to_string_lossy().into_owned(),
        });
    }

    let manifest_path = out_dir.join("font_manifest.json");
    let manifest_json_str = serde_json::to_string_pretty(&serde_json::json!({
        "fonts": fonts,
        "artifacts": artifacts,
    }))?;
    atomic_write(&manifest_path, manifest_json_str.as_bytes())?;

    let html_path = out_dir.join("font_searcher_handoff.html");
    let html = build_handoff_html(&fonts, &artifacts);
    atomic_write(&html_path, html.as_bytes())?;

    Ok(FontSetReport {
        output_dir: out_dir.to_string_lossy().into_owned(),
        fonts,
        artifacts,
        handoff_html: html_path.to_string_lossy().into_owned(),
        manifest_json: manifest_path.to_string_lossy().into_owned(),
    })
}

fn strip_subset_prefix(name: &str) -> (String, bool) {
    if let Some((prefix, rest)) = name.split_once('+') {
        if prefix.len() == 6 && prefix.chars().all(|c| c.is_ascii_uppercase()) {
            return (rest.to_string(), true);
        }
    }
    (name.to_string(), false)
}

fn resolve_font_descriptor(
    doc: &Document,
    fdict: &Dictionary,
) -> (Option<ObjectId>, Option<String>, i64) {
    let desc_ref = fdict
        .get(b"FontDescriptor")
        .ok()
        .and_then(|o| o.as_reference().ok())
        .or_else(|| {
            let desc_arr = fdict.get(b"DescendantFonts").ok()?.as_array().ok()?;
            let cid_id = desc_arr.first()?.as_reference().ok()?;
            let cid_dict = doc.get_dictionary(cid_id).ok()?;
            cid_dict.get(b"FontDescriptor").ok()?.as_reference().ok()
        });

    let Some(did) = desc_ref else {
        return (None, None, 0);
    };
    let Ok(ddict) = doc.get_dictionary(did) else {
        return (None, None, 0);
    };
    let flags = ddict.get(b"Flags").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);

    for (key, ext) in [
        (b"FontFile2".as_slice(), "ttf"),
        (b"FontFile3".as_slice(), "otf"),
        (b"FontFile".as_slice(), "pfb"),
    ] {
        if let Ok(Object::Reference(sid)) = ddict.get(key) {
            return (Some(*sid), Some(ext.to_string()), flags);
        }
    }
    (None, None, flags)
}

fn collect_page_font_samples(doc: &Document, page_id: ObjectId) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let raw = doc
        .get_page_content_with_limit(page_id, 64 * 1024 * 1024)
        .unwrap_or_default();
    let Ok(content) = Content::decode(&raw) else {
        return map;
    };
    let mut cur_font = String::new();
    for op in content.operations {
        match op.operator.as_str() {
            "Tf" => {
                if let Some(Object::Name(n)) = op.operands.first() {
                    cur_font = String::from_utf8_lossy(n).into_owned();
                }
            }
            "Tj" if !cur_font.is_empty() => {
                if let Some(obj) = op.operands.first() {
                    if let Some(s) = crate::ops::decode_pdf_string(obj) {
                        let entry = map.entry(cur_font.clone()).or_default();
                        if entry.len() < 120 {
                            entry.push_str(&s);
                        }
                    }
                }
            }
            "TJ" if !cur_font.is_empty() => {
                if let Some(Object::Array(arr)) = op.operands.first() {
                    let entry = map.entry(cur_font.clone()).or_default();
                    for item in arr {
                        if entry.len() >= 120 {
                            break;
                        }
                        if let Some(s) = crate::ops::decode_pdf_string(item) {
                            entry.push_str(&s);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    map
}

fn sanitize_slug(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

fn build_specimen_string(sample: &str) -> String {
    let cleaned: String = sample
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(48)
        .collect();
    if cleaned.trim().len() >= 4 {
        cleaned.trim().to_string()
    } else {
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ 0123456789".to_string()
    }
}

fn build_specimen_svg(font: &PdfFontInfo, specimen: &str) -> String {
    let family = font.clean_name.replace(['"', '<', '>', '&'], "");
    let weight = if font.is_bold { "bold" } else { "normal" };
    let style = if font.is_italic { "italic" } else { "normal" };
    let fallback = if font.is_monospace {
        "monospace"
    } else if font.is_serif {
        "serif"
    } else {
        "sans-serif"
    };
    let escaped = specimen
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let subtype = &font.subtype;
    let is_subset = font.is_subset;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="320" viewBox="0 0 1200 320">
  <rect width="1200" height="320" fill="#FFFFFF"/>
  <text x="40" y="96" fill="#000000" font-family="'{family}', {fallback}" font-weight="{weight}" font-style="{style}" font-size="56">{escaped}</text>
  <text x="40" y="180" fill="#000000" font-family="'{family}', {fallback}" font-weight="{weight}" font-style="{style}" font-size="42">Hamburgefonstiv 0123456789</text>
  <text x="40" y="260" fill="#444444" font-family="monospace" font-size="20">PDF Font: {family} | Subtype: {subtype} | Subset: {is_subset}</text>
</svg>
"##
    )
}

fn render_high_contrast_specimen_png(
    path: &PathBuf,
    font: &PdfFontInfo,
    specimen: &str,
) -> Result<()> {
    let width = 1200u32;
    let height = 260u32;
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(width, height, Rgba([255, 255, 255, 255]));

    let line1: String = specimen.chars().take(28).collect();
    let line2 = format!(
        "{} [{}]",
        font.clean_name,
        if font.is_serif {
            "Serif"
        } else if font.is_monospace {
            "Mono"
        } else {
            "Sans"
        }
    );
    draw_bitmap_text(&mut img, 40, 48, 6, &line1, [0, 0, 0, 255]);
    draw_bitmap_text(&mut img, 40, 156, 4, &line2, [40, 40, 40, 255]);

    img.save(path)?;
    Ok(())
}

fn draw_bitmap_text(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    start_x: i32,
    start_y: i32,
    scale: i32,
    text: &str,
    color: [u8; 4],
) {
    let (w, h) = img.dimensions();
    for (ci, ch) in text.chars().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = start_x + (ci as i32) * (6 * scale);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = gx + col * scale + dx;
                            let py = start_y + (row as i32) * scale + dy;
                            if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                                img.put_pixel(px as u32, py as u32, Rgba(color));
                            }
                        }
                    }
                }
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        ' ' => [0; 7],
        _ => [0b00000, 0b00000, 0b00100, 0b00000, 0b00100, 0b00000, 0b00000],
    }
}

fn build_handoff_html(fonts: &[PdfFontInfo], artifacts: &[FontSetArtifact]) -> String {
    let mut rows = String::new();
    for (f, a) in fonts.iter().zip(artifacts.iter()) {
        let langs = if f.complete_languages.is_empty() {
            format!("Partial ({:.0}% Latin)", f.latin_coverage_pct)
        } else {
            f.complete_languages.join(", ")
        };
        rows.push_str(&format!(
            "<tr><td><b>{}</b><br><small>{}</small></td><td>{}</td><td>{}</td><td>{}</td><td><code>{}</code></td><td>{}</td></tr>\n",
            f.clean_name,
            f.base_font,
            f.subtype,
            if f.is_subset { "Subset" } else { "Full" },
            langs,
            a.specimen_png,
            a.embedded_font_file.as_deref().unwrap_or("Not embedded")
        ));
    }
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>pede-ef Font Searcher Handoff</title>
<style>body{{font-family:Segoe UI,sans-serif;background:#141518;color:#e6e9ef;padding:24px}}
table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #2f343e;padding:10px;text-align:left}}
a{{color:#60a5fa}}</style></head>
<body>
<h1>pede-ef Font Set &amp; Font Searcher Handoff</h1>
<p>Upload any generated <code>specimens/*.png</code> or <code>specimens/*.svg</code> to:
<a href="https://www.myfonts.com/pages/whatthefont" target="_blank">WhatTheFont</a> |
<a href="https://www.fontsquirrel.com/matcherator" target="_blank">FontSquirrel Matcherator</a> |
<a href="https://www.identifont.com/" target="_blank">Identifont</a></p>
<table><thead><tr><th>Font</th><th>Type</th><th>Subset</th><th>Keyboard Sets</th><th>Specimen File</th><th>Embedded Font</th></tr></thead>
<tbody>{rows}</tbody></table></body></html>"#
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontMetricsDetail {
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_monospace: bool,
    pub glyph_count: u16,
    pub family_name: String,
    pub subfamily_name: String,
    pub full_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlyphSvgResult {
    pub ch: char,
    pub glyph_id: u16,
    pub advance_width: u16,
    pub units_per_em: u16,
    pub path_d: String,
    pub svg: String,
    pub view_box: [f32; 4],
}

pub fn inspect_sfnt_metrics(font_bytes: &[u8]) -> Option<FontMetricsDetail> {
    let face = ttf_parser::Face::parse(font_bytes, 0).ok()?;
    let mut family_name = String::new();
    let mut subfamily_name = String::new();
    let mut full_name = String::new();
    for name in face.names() {
        if let Some(s) = name.to_string() {
            match name.name_id {
                ttf_parser::name_id::FAMILY if family_name.is_empty() => family_name = s,
                ttf_parser::name_id::SUBFAMILY if subfamily_name.is_empty() => subfamily_name = s,
                ttf_parser::name_id::FULL_NAME if full_name.is_empty() => full_name = s,
                _ => {}
            }
        }
    }
    Some(FontMetricsDetail {
        units_per_em: face.units_per_em(),
        ascender: face.ascender(),
        descender: face.descender(),
        line_gap: face.line_gap(),
        is_bold: face.is_bold(),
        is_italic: face.is_italic(),
        is_monospace: face.is_monospaced(),
        glyph_count: face.number_of_glyphs(),
        family_name,
        subfamily_name,
        full_name,
    })
}

struct SvgOutlineSink {
    d: String,
    ascender: f32,
}

impl ttf_parser::OutlineBuilder for SvgOutlineSink {
    fn move_to(&mut self, x: f32, y: f32) {
        let uy = self.ascender - y;
        self.d.push_str(&format!("M{x:.2} {uy:.2} "));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let uy = self.ascender - y;
        self.d.push_str(&format!("L{x:.2} {uy:.2} "));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let uy1 = self.ascender - y1;
        let uy = self.ascender - y;
        self.d.push_str(&format!("Q{x1:.2} {uy1:.2} {x:.2} {uy:.2} "));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let uy1 = self.ascender - y1;
        let uy2 = self.ascender - y2;
        let uy = self.ascender - y;
        self.d
            .push_str(&format!("C{x1:.2} {uy1:.2} {x2:.2} {uy2:.2} {x:.2} {uy:.2} "));
    }

    fn close(&mut self) {
        self.d.push_str("Z ");
    }
}

/// Extracts a clean upright SVG path & `<svg>` document for `ch` from raw `.ttf`/`.otf` bytes.
pub fn extract_glyph_svg(font_bytes: &[u8], ch: char) -> Option<GlyphSvgResult> {
    let face = ttf_parser::Face::parse(font_bytes, 0).ok()?;
    let gid = face.glyph_index(ch)?;
    let upm = face.units_per_em().max(1);
    let asc = face.ascender() as f32;
    let desc = face.descender() as f32;
    let adv = face.glyph_hor_advance(gid).unwrap_or(upm / 2);

    let mut sink = SvgOutlineSink {
        d: String::new(),
        ascender: asc,
    };
    let bbox = face.outline_glyph(gid, &mut sink);
    let path_d = sink.d.trim().to_string();
    let total_h = (asc - desc).max(upm as f32);
    let vb = if let Some(bb) = bbox {
        let min_x = (bb.x_min as f32).min(0.0);
        let max_x = (bb.x_max as f32).max(adv as f32);
        let top = (asc - bb.y_max as f32).min(0.0);
        let bot = (asc - bb.y_min as f32).max(total_h);
        [min_x, top, (max_x - min_x).max(1.0), (bot - top).max(1.0)]
    } else {
        [0.0, 0.0, (adv as f32).max(1.0), total_h]
    };

    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{:.1} {:.1} {:.1} {:.1}\">\n  <path d=\"{}\" fill=\"currentColor\"/>\n</svg>",
        vb[0], vb[1], vb[2], vb[3], path_d
    );

    Some(GlyphSvgResult {
        ch,
        glyph_id: gid.0,
        advance_width: adv,
        units_per_em: upm,
        path_d,
        svg,
        view_box: vb,
    })
}

#[cfg(test)]
mod glyph_svg_tests {
    use super::*;

    #[test]
    fn extracts_glyph_svg_from_system_font_when_present() {
        let win_arial = std::path::Path::new("C:\\Windows\\Fonts\\arial.ttf");
        if win_arial.is_file() {
            let bytes = std::fs::read(win_arial).unwrap();
            let metrics = inspect_sfnt_metrics(&bytes).expect("arial metrics");
            assert!(metrics.units_per_em >= 512);
            let res = extract_glyph_svg(&bytes, 'A').expect("glyph A svg");
            assert!(!res.path_d.is_empty());
            assert!(res.svg.contains("<svg") && res.svg.contains("<path"));
        }
    }
}
