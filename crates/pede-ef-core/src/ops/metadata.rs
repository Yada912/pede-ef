use crate::error::Result;
use crate::ops::decode_pdf_string;
use chrono::{Local, Utc};
use lopdf::{Dictionary, Document, Object, Stream};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PdfMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub creation_date: Option<String>,
    pub mod_date: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub trapped: Option<String>,
    #[serde(default)]
    pub custom: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PdfCatalogAttributes {
    pub pdf_version: String,
    pub language: Option<String>,
    pub page_layout: Option<String>,
    pub page_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PdfRevisionVersion {
    pub revision_number: usize,
    pub byte_end_offset: usize,
    pub size_bytes: u64,
    pub is_current: bool,
}

const STANDARD_KEYS: &[&str] = &[
    "Title",
    "Author",
    "Subject",
    "Keywords",
    "Creator",
    "Producer",
    "CreationDate",
    "ModDate",
    "Owner",
    "Trapped",
];

pub fn format_pdf_date_human(raw: &str) -> String {
    let trimmed = raw.trim();
    let digits_part = trimmed.strip_prefix("D:").unwrap_or(trimmed);
    let digits: String = digits_part.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 14 {
        format!(
            "{}-{}-{} {}:{}:{}",
            &digits[0..4],
            &digits[4..6],
            &digits[6..8],
            &digits[8..10],
            &digits[10..12],
            &digits[12..14]
        )
    } else if digits.len() >= 8 {
        format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8])
    } else {
        raw.to_string()
    }
}

pub fn human_to_pdf_date(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() || s.starts_with("D:") {
        return s.to_string();
    }
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 14 {
        format!("D:{}Z", &digits[..14])
    } else if digits.len() >= 8 {
        format!("D:{}000000Z", &digits[..8])
    } else {
        s.to_string()
    }
}

pub fn pdf_date_now() -> String {
    Utc::now().format("D:%Y%m%d%H%M%SZ").to_string()
}

pub fn local_now_human() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn read_metadata(doc: &Document) -> PdfMetadata {
    let mut meta = PdfMetadata::default();
    let info_dict = match doc.trailer.get(b"Info") {
        Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
        Ok(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    let Some(dict) = info_dict else {
        return meta;
    };

    for (key, val) in dict.iter() {
        let key_str = String::from_utf8_lossy(key).into_owned();
        let Some(text) = decode_pdf_string(val) else {
            continue;
        };
        match key_str.as_str() {
            "Title" => meta.title = Some(text),
            "Author" => meta.author = Some(text),
            "Subject" => meta.subject = Some(text),
            "Keywords" => meta.keywords = Some(text),
            "Creator" => meta.creator = Some(text),
            "Producer" => meta.producer = Some(text),
            "CreationDate" => meta.creation_date = Some(text),
            "ModDate" => meta.mod_date = Some(text),
            "Owner" => meta.owner = Some(text),
            "Trapped" => meta.trapped = Some(text),
            _ => {
                meta.custom.insert(key_str, text);
            }
        }
    }
    meta
}

pub fn write_metadata(doc: &mut Document, meta: &PdfMetadata) -> Result<()> {
    let info_id = match doc.trailer.get(b"Info") {
        Ok(Object::Reference(id)) => *id,
        _ => {
            let id = doc.add_object(Object::Dictionary(Dictionary::new()));
            doc.trailer.set("Info", Object::Reference(id));
            id
        }
    };

    {
        let dict = doc.get_dictionary_mut(info_id)?;
        // Remove previous standard & custom keys that are cleared
        let existing_keys: Vec<Vec<u8>> = dict.iter().map(|(k, _)| k.clone()).collect();
        for k in existing_keys {
            let ks = String::from_utf8_lossy(&k);
            if STANDARD_KEYS.contains(&ks.as_ref()) || !meta.custom.contains_key(ks.as_ref()) {
                dict.remove(&k);
            }
        }

        let pairs: [(&str, &Option<String>); 9] = [
            ("Title", &meta.title),
            ("Author", &meta.author),
            ("Subject", &meta.subject),
            ("Keywords", &meta.keywords),
            ("Creator", &meta.creator),
            ("Producer", &meta.producer),
            ("CreationDate", &meta.creation_date),
            ("ModDate", &meta.mod_date),
            ("Owner", &meta.owner),
        ];
        for (k, v) in pairs {
            if let Some(s) = v {
                dict.set(k, lopdf::text_string(s));
            }
        }
        if let Some(trapped) = &meta.trapped {
            if !trapped.trim().is_empty() {
                dict.set("Trapped", Object::Name(trapped.trim().as_bytes().to_vec()));
            }
        }
        for (k, v) in &meta.custom {
            dict.set(k.as_bytes().to_vec(), lopdf::text_string(v));
        }
    }

    // Sync XMP metadata stream if catalog already has `/Metadata` (or create clean XMP packet)
    let xmp_xml = build_xmp_packet(meta);
    let catalog_id = doc.trailer.get(b"Root").ok().and_then(|o| o.as_reference().ok());
    if let Some(cat_id) = catalog_id {
        let existing_meta_id = doc
            .get_dictionary(cat_id)
            .ok()
            .and_then(|d| d.get(b"Metadata").ok())
            .and_then(|o| o.as_reference().ok());

        let mut xmp_dict = Dictionary::new();
        xmp_dict.set("Type", Object::Name(b"Metadata".to_vec()));
        xmp_dict.set("Subtype", Object::Name(b"XML".to_vec()));
        let stream = Stream::new(xmp_dict, xmp_xml.into_bytes());
        if let Some(mid) = existing_meta_id {
            doc.objects.insert(mid, Object::Stream(stream));
        } else {
            let mid = doc.add_object(Object::Stream(stream));
            if let Ok(cat) = doc.get_dictionary_mut(cat_id) {
                cat.set("Metadata", Object::Reference(mid));
            }
        }
    }

    Ok(())
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn build_xmp_packet(meta: &PdfMetadata) -> String {
    let title = meta.title.as_deref().map(escape_xml).unwrap_or_default();
    let author = meta.author.as_deref().map(escape_xml).unwrap_or_default();
    let subject = meta.subject.as_deref().map(escape_xml).unwrap_or_default();
    let keywords = meta.keywords.as_deref().map(escape_xml).unwrap_or_default();
    let creator = meta.creator.as_deref().map(escape_xml).unwrap_or_default();
    let producer = meta.producer.as_deref().map(escape_xml).unwrap_or_default();
    let owner = meta.owner.as_deref().map(escape_xml).unwrap_or_default();
    format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:xmpRights="http://ns.adobe.com/xap/1.0/rights/">
   <dc:title><rdf:Alt><rdf:li xml:lang="x-default">{title}</rdf:li></rdf:Alt></dc:title>
   <dc:creator><rdf:Seq><rdf:li>{author}</rdf:li></rdf:Seq></dc:creator>
   <dc:description><rdf:Alt><rdf:li xml:lang="x-default">{subject}</rdf:li></rdf:Alt></dc:description>
   <pdf:Keywords>{keywords}</pdf:Keywords>
   <pdf:Producer>{producer}</pdf:Producer>
   <xmp:CreatorTool>{creator}</xmp:CreatorTool>
   <xmpRights:Owner><rdf:Bag><rdf:li>{owner}</rdf:li></rdf:Bag></xmpRights:Owner>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#
    )
}

pub fn read_catalog_attributes(doc: &Document) -> PdfCatalogAttributes {
    let mut out = PdfCatalogAttributes {
        pdf_version: doc.version.clone(),
        ..Default::default()
    };
    let Ok(cat) = doc.catalog() else {
        return out;
    };
    out.language = cat.get(b"Lang").ok().and_then(decode_pdf_string);
    out.page_layout = cat.get(b"PageLayout").ok().and_then(decode_pdf_string);
    out.page_mode = cat.get(b"PageMode").ok().and_then(decode_pdf_string);
    out
}

pub fn write_catalog_attributes(doc: &mut Document, attrs: &PdfCatalogAttributes) -> Result<()> {
    if !attrs.pdf_version.trim().is_empty() {
        doc.version = attrs.pdf_version.trim().to_string();
    }
    let cat_id = doc.trailer.get(b"Root")?.as_reference()?;
    let cat = doc.get_dictionary_mut(cat_id)?;
    match attrs.language.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(lang) => cat.set("Lang", lopdf::text_string(lang)),
        None => {
            cat.remove(b"Lang");
        }
    }
    match attrs.page_layout.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pl) => cat.set("PageLayout", Object::Name(pl.as_bytes().to_vec())),
        None => {
            cat.remove(b"PageLayout");
        }
    }
    match attrs.page_mode.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pm) => cat.set("PageMode", Object::Name(pm.as_bytes().to_vec())),
        None => {
            cat.remove(b"PageMode");
        }
    }
    Ok(())
}

/// Detect incremental update `%%EOF` revisions inside raw PDF bytes.
pub fn detect_pdf_eof_revisions(raw_bytes: &[u8]) -> Vec<PdfRevisionVersion> {
    let needle = b"%%EOF";
    let mut ends = Vec::new();
    let mut i = 0usize;
    while i + needle.len() <= raw_bytes.len() {
        if &raw_bytes[i..i + needle.len()] == needle {
            let mut end = i + needle.len();
            while end < raw_bytes.len() && (raw_bytes[end] == b'\r' || raw_bytes[end] == b'\n') {
                end += 1;
            }
            ends.push(end);
            i = end;
        } else {
            i += 1;
        }
    }
    let total = ends.len();
    ends.into_iter()
        .enumerate()
        .map(|(idx, end)| PdfRevisionVersion {
            revision_number: idx + 1,
            byte_end_offset: end,
            size_bytes: end as u64,
            is_current: idx + 1 == total,
        })
        .collect()
}

pub fn extract_pdf_revision_bytes(raw_bytes: &[u8], byte_end_offset: usize) -> Vec<u8> {
    raw_bytes[..byte_end_offset.min(raw_bytes.len())].to_vec()
}
