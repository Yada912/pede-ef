use crate::error::Result;
use crate::ops::decode_pdf_string;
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
    pub custom: BTreeMap<String, String>,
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
];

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

        let pairs: [(&str, &Option<String>); 8] = [
            ("Title", &meta.title),
            ("Author", &meta.author),
            ("Subject", &meta.subject),
            ("Keywords", &meta.keywords),
            ("Creator", &meta.creator),
            ("Producer", &meta.producer),
            ("CreationDate", &meta.creation_date),
            ("ModDate", &meta.mod_date),
        ];
        for (k, v) in pairs {
            if let Some(s) = v {
                dict.set(k, lopdf::text_string(s));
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
    format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
   <dc:title><rdf:Alt><rdf:li xml:lang="x-default">{title}</rdf:li></rdf:Alt></dc:title>
   <dc:creator><rdf:Seq><rdf:li>{author}</rdf:li></rdf:Seq></dc:creator>
   <dc:description><rdf:Alt><rdf:li xml:lang="x-default">{subject}</rdf:li></rdf:Alt></dc:description>
   <pdf:Keywords>{keywords}</pdf:Keywords>
   <pdf:Producer>{producer}</pdf:Producer>
   <xmp:CreatorTool>{creator}</xmp:CreatorTool>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#
    )
}
