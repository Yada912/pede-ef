use image::{ImageBuffer, ImageEncoder, Rgba};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};
use pede_ef_core::ops::codes::{classify_code_text, CodeContentKind};
use pede_ef_core::ops::export::{export_document, save_document_to_bytes, ExportMode};
use pede_ef_core::ops::fonts::{generate_font_set_package, inspect_fonts};
use pede_ef_core::ops::images::{
    add_image_to_page, extract_image_flattened_white, extract_image_original,
    extract_image_raw_unmasked, insert_images_as_pages, list_page_images, remove_image_from_page,
    ImagePlacement, OriginalImageFormat,
};
use pede_ef_core::ops::links::{add_link, list_page_links, remove_link, update_link, LinkTarget};
use pede_ef_core::ops::merge::{merge_pdfs, MergeInput};
use pede_ef_core::ops::metadata::{read_metadata, write_metadata, PdfMetadata};
use pede_ef_core::ops::pages::{
    delete_pages, extract_pages, reorder_pages, resize_pages, rotate_pages, set_orientation,
    Orientation, PaperSize, ResizeMode,
};
use pede_ef_core::ops::sign::{add_signature, SignatureAppearance, SignatureOptions};
use pede_ef_core::ops::svg::{add_svg_to_page, SvgPlacement};
use pede_ef_core::ops::text::{add_text_box, edit_text_run, list_page_text_runs, TextAlign, TextBoxSpec};
use pede_ef_core::ops::vectors::{export_vector_to_svg, list_page_vectors};
use pede_ef_core::{EditHistory, PdfDocumentHandle, SafeProject};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pede_ef_core_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_png_bytes(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(w, h, Rgba(rgba));
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(Cursor::new(&mut out))
        .write_image(img.as_raw(), w, h, image::ColorType::Rgba8.into())
        .unwrap();
    out
}

fn make_jpeg_bytes(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let img: ImageBuffer<image::Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(w, h, image::Rgb(rgb));
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut out), 92)
        .encode(img.as_raw(), w, h, image::ColorType::Rgb8.into())
        .unwrap();
    out
}

fn build_rich_fixture_pdf(num_pages: usize) -> Document {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = {
        let mut f = Dictionary::new();
        f.set("Type", Object::Name(b"Font".to_vec()));
        f.set("Subtype", Object::Name(b"Type1".to_vec()));
        f.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
        f.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
        doc.add_object(Object::Dictionary(f))
    };

    let mut kids = Vec::with_capacity(num_pages);
    for i in 0..num_pages {
        let mut ops = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec![Object::Name(b"F1".to_vec()), Object::Real(14.0)]),
            Operation::new("Td", vec![Object::Real(72.0), Object::Real(720.0)]),
            Operation::new(
                "Tj",
                vec![lopdf::text_string(&format!("Page {} Heading", i + 1))],
            ),
            Operation::new("ET", vec![]),
            // Vector rectangle + Bezier curve
            Operation::new("q", vec![]),
            Operation::new("rg", vec![Object::Real(0.2), Object::Real(0.4), Object::Real(0.8)]),
            Operation::new("RG", vec![Object::Real(0.1), Object::Real(0.1), Object::Real(0.1)]),
            Operation::new("w", vec![Object::Real(2.0)]),
            Operation::new("m", vec![Object::Real(72.0), Object::Real(600.0)]),
            Operation::new("l", vec![Object::Real(272.0), Object::Real(600.0)]),
            Operation::new(
                "c",
                vec![
                    Object::Real(272.0),
                    Object::Real(650.0),
                    Object::Real(120.0),
                    Object::Real(680.0),
                    Object::Real(72.0),
                    Object::Real(650.0),
                ],
            ),
            Operation::new("b", vec![]),
            Operation::new("Q", vec![]),
        ];
        let _ = &mut ops;
        let encoded = Content { operations: ops }.encode().unwrap();
        let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), encoded)));

        let mut fonts = Dictionary::new();
        fonts.set("F1", Object::Reference(font_id));
        let mut res = Dictionary::new();
        res.set("Font", Object::Dictionary(fonts));

        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(pages_id));
        page.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(612),
                Object::Integer(792),
            ]),
        );
        page.set("Resources", Object::Dictionary(res));
        page.set("Contents", Object::Reference(content_id));
        let pid = doc.add_object(Object::Dictionary(page));
        kids.push(Object::Reference(pid));
    }

    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(kids));
    pages.set("Count", Object::Integer(num_pages as i64));
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let cat_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(cat_id));
    doc
}

#[test]
fn pages_merge_orientation_and_paper_size() {
    let mut doc1 = build_rich_fixture_pdf(3);
    let doc2 = build_rich_fixture_pdf(2);

    // Interleave pages from doc1 and doc2 in custom order
    let mut merged = merge_pdfs(&[
        MergeInput::Document {
            doc: &doc1,
            pages: Some(vec![2, 0]),
        },
        MergeInput::Document {
            doc: &doc2,
            pages: Some(vec![1]),
        },
    ])
    .unwrap();
    assert_eq!(merged.get_pages().len(), 3);

    rotate_pages(&mut merged, &[0], 90).unwrap();
    set_orientation(&mut merged, &[1], Orientation::Landscape).unwrap();
    resize_pages(&mut merged, &[2], PaperSize::A4, ResizeMode::Fit).unwrap();

    let pages = merged.get_pages();
    let p2_id = *pages.values().nth(2).unwrap();
    let mb = pede_ef_core::ops::page_media_box(&merged, p2_id);
    assert!((mb[2] - 595.28).abs() < 0.1);

    reorder_pages(&mut merged, &[2, 0, 1, 0]).unwrap();
    assert_eq!(merged.get_pages().len(), 4);
    delete_pages(&mut merged, &[3]).unwrap();
    assert_eq!(merged.get_pages().len(), 3);

    let extracted = extract_pages(&mut doc1, &[1, 2]).unwrap();
    assert_eq!(extracted.get_pages().len(), 2);
}

#[test]
fn images_vectors_fonts_text_links_sign_metadata_and_safe_project() {
    let dir = temp_dir("full_ops");
    let mut doc = build_rich_fixture_pdf(1);

    // 1. Add JPEG + PNG images, list, extract in original format, remove, and insert as pages
    let jpg_bytes = make_jpeg_bytes(32, 24, [200, 40, 20]);
    let png_bytes = make_png_bytes(16, 16, [10, 180, 90, 220]);

    let im1 = add_image_to_page(
        &mut doc,
        0,
        &jpg_bytes,
        ImagePlacement {
            x_pt: 100.0,
            y_pt: 200.0,
            width_pt: 120.0,
            height_pt: 90.0,
            rotation_deg: 15.0,
        },
    )
    .unwrap();
    let _im2 = add_image_to_page(
        &mut doc,
        0,
        &png_bytes,
        ImagePlacement {
            x_pt: 260.0,
            y_pt: 200.0,
            width_pt: 64.0,
            height_pt: 64.0,
            rotation_deg: 0.0,
        },
    )
    .unwrap();

    let imgs = list_page_images(&doc, 0).unwrap();
    assert_eq!(imgs.len(), 2);
    let jpg_info = imgs.iter().find(|i| i.xobject_name == im1).unwrap();
    assert_eq!(jpg_info.original_format, OriginalImageFormat::Jpeg);
    assert!(jpg_info.bbox_pt.is_some());

    let extracted_jpg = extract_image_original(&doc, jpg_info.object_id).unwrap();
    assert_eq!(extracted_jpg.extension, "jpg");
    assert_eq!(extracted_jpg.bytes, jpg_bytes); // 100% lossless original bytes!

    assert!(remove_image_from_page(&mut doc, 0, &im1).unwrap());
    assert_eq!(list_page_images(&doc, 0).unwrap().len(), 1);

    let created = insert_images_as_pages(&mut doc, &[png_bytes], 1, Some(PaperSize::Letter)).unwrap();
    assert_eq!(created, vec![1]);
    assert_eq!(doc.get_pages().len(), 2);

    // 2. Vectors -> SVG
    let vectors = list_page_vectors(&doc, 0).unwrap();
    assert!(!vectors.is_empty());
    let svg = export_vector_to_svg(&vectors[0], 792.0);
    assert!(svg.contains("<svg") && svg.contains("<path d=\"M"));

    // 3. Fonts & Font Searcher Handoff Pack
    let fonts = inspect_fonts(&doc, None).unwrap();
    assert!(fonts.iter().any(|f| f.clean_name == "Helvetica"));
    let font_dir = dir.join("font_handoff");
    let report = generate_font_set_package(&doc, &font_dir, None).unwrap();
    assert!(!report.artifacts.is_empty());
    assert!(PathBuf::from(&report.handoff_html).is_file());
    assert!(PathBuf::from(&report.artifacts[0].specimen_png).is_file());
    assert!(PathBuf::from(&report.artifacts[0].specimen_svg).is_file());

    // 4. Text listing, surgical editing & text boxes
    let runs = list_page_text_runs(&doc, 0).unwrap();
    assert!(!runs.is_empty());
    edit_text_run(&mut doc, 0, 0, "Updated Title").unwrap();
    let runs_after = list_page_text_runs(&doc, 0).unwrap();
    assert!(runs_after.iter().any(|r| r.text == "Updated Title"));

    add_text_box(
        &mut doc,
        0,
        &TextBoxSpec {
            text: "Wrapped note inside box".into(),
            align: TextAlign::Center,
            bg_color_rgb: Some([245, 245, 245]),
            border_color_rgb: Some([80, 80, 80]),
            ..Default::default()
        },
    )
    .unwrap();

    // 5. Hyperlinks CRUD
    let link_id = add_link(
        &mut doc,
        0,
        [72.0, 500.0, 220.0, 520.0],
        LinkTarget::Uri("https://example.com".into()),
    )
    .unwrap();
    assert_eq!(list_page_links(&doc, 0).unwrap().len(), 1);
    update_link(
        &mut doc,
        0,
        link_id,
        None,
        Some(LinkTarget::Uri("https://rust-lang.org".into())),
    )
    .unwrap();
    assert_eq!(
        list_page_links(&doc, 0).unwrap()[0].target,
        LinkTarget::Uri("https://rust-lang.org".into())
    );
    assert!(remove_link(&mut doc, 0, link_id).unwrap());

    // 6. Signature & Metadata
    add_signature(
        &mut doc,
        0,
        [72.0, 100.0, 180.0, 48.0],
        &SignatureAppearance::DrawnStrokes(vec![vec![(0.0, 0.2), (0.5, 0.8), (1.0, 0.3)]]),
        &SignatureOptions::default(),
    )
    .unwrap();

    let meta = PdfMetadata {
        title: Some("Contract Spec".into()),
        author: Some("pede-ef".into()),
        ..Default::default()
    };
    write_metadata(&mut doc, &meta).unwrap();
    let read_back = read_metadata(&doc);
    assert_eq!(read_back.title.as_deref(), Some("Contract Spec"));

    // 7. SafeProject (.pedeef), EditHistory, mmap + Incremental Original-Context Export
    let base_pdf = dir.join("base.pdf");
    let mut base_doc = build_rich_fixture_pdf(2);
    let base_bytes = save_document_to_bytes(&mut base_doc).unwrap();
    fs::write(&base_pdf, &base_bytes).unwrap();

    let mut proj = SafeProject::create_new(&dir.join("work.pedeef"), Some(&base_pdf)).unwrap();
    proj.record_op("write_metadata", serde_json::json!({"title": "Modified"}))
        .unwrap();
    let snap_bytes = save_document_to_bytes(&mut doc).unwrap();
    proj.save_working_snapshot(&snap_bytes).unwrap();

    let reopened_proj = SafeProject::open(&dir.join("work.pedeef")).unwrap();
    assert_eq!(reopened_proj.journal.len(), 1);
    assert!(reopened_proj.load_working_snapshot().unwrap().is_some());

    let mut history = EditHistory::default();
    history.push("initial", base_bytes.clone());
    assert!(history.can_undo());

    let mut handle = PdfDocumentHandle::open_mmap(&base_pdf).unwrap();
    let summary = handle.summary().unwrap();
    assert_eq!(summary.page_count, 2);

    // Mutate metadata and export incrementally preserving original bytes untouched
    write_metadata(handle.ensure_loaded_doc().unwrap(), &meta).unwrap();
    let inc_out = dir.join("incremental.pdf");
    let stats = export_document(&mut handle, &inc_out, ExportMode::OriginalContextIncremental).unwrap();
    assert!(stats.bytes_written > base_bytes.len() as u64);

    // Verify exported PDF reloads cleanly and has updated metadata
    let reloaded = Document::load(&inc_out).unwrap();
    assert_eq!(read_metadata(&reloaded).title.as_deref(), Some("Contract Spec"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn large_500_page_mmap_and_incremental_export() {
    let dir = temp_dir("large_500p");
    let large_pdf = dir.join("large_500.pdf");
    let mut doc = build_rich_fixture_pdf(500);
    let bytes = save_document_to_bytes(&mut doc).unwrap();
    fs::write(&large_pdf, &bytes).unwrap();

    let mut handle = PdfDocumentHandle::open_mmap(&large_pdf).unwrap();
    let summary = handle.summary().unwrap();
    assert_eq!(summary.page_count, 500);

    let meta = PdfMetadata {
        title: Some("500-Page Stress".into()),
        ..Default::default()
    };
    write_metadata(handle.ensure_loaded_doc().unwrap(), &meta).unwrap();
    let out = dir.join("large_500_inc.pdf");
    let stats = export_document(&mut handle, &out, ExportMode::OriginalContextIncremental).unwrap();
    let delta = stats.incremental_delta_bytes.unwrap_or(0);
    assert!(delta < 64 * 1024, "incremental delta should be tiny, got {delta}");

    let reloaded = Document::load(&out).unwrap();
    assert_eq!(reloaded.get_pages().len(), 500);
    assert_eq!(read_metadata(&reloaded).title.as_deref(), Some("500-Page Stress"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ctm_text_runs_invisible_filter_and_font_language_coverage() {
    use pede_ef_core::ops::fonts::{
        evaluate_keyboard_languages, filter_text_to_existing_glyphs, parse_sfnt_cmap_codepoints,
        parse_tounicode_chars,
    };
    use std::collections::BTreeSet;

    // 1. Test CTM transform & skipping invisible `3 Tr` OCR text
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut f = Dictionary::new();
    f.set("Type", Object::Name(b"Font".to_vec()));
    f.set("Subtype", Object::Name(b"Type1".to_vec()));
    f.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    f.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
    let fid = doc.add_object(Object::Dictionary(f));

    let ops = vec![
        Operation::new("q", vec![]),
        Operation::new(
            "cm",
            vec![
                Object::Real(2.0),
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(2.0),
                Object::Real(50.0),
                Object::Real(100.0),
            ],
        ),
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec![Object::Name(b"F1".to_vec()), Object::Real(10.0)]),
        Operation::new("Td", vec![Object::Real(10.0), Object::Real(20.0)]),
        Operation::new("Tj", vec![lopdf::text_string("Visible")]),
        Operation::new("Tr", vec![Object::Integer(3)]),
        Operation::new("Tj", vec![lopdf::text_string("HiddenOCR")]),
        Operation::new("ET", vec![]),
        Operation::new("Q", vec![]),
    ];
    let encoded = Content { operations: ops }.encode().unwrap();
    let cid = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), encoded)));
    let mut fonts = Dictionary::new();
    fonts.set("F1", Object::Reference(fid));
    let mut res = Dictionary::new();
    res.set("Font", Object::Dictionary(fonts));
    let mut page = Dictionary::new();
    page.set("Type", Object::Name(b"Page".to_vec()));
    page.set("Parent", Object::Reference(pages_id));
    page.set(
        "MediaBox",
        Object::Array(vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(612),
            Object::Integer(792),
        ]),
    );
    page.set("Resources", Object::Dictionary(res));
    page.set("Contents", Object::Reference(cid));
    let pid = doc.add_object(Object::Dictionary(page));
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(vec![Object::Reference(pid)]));
    pages.set("Count", Object::Integer(1));
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let mut cat = Dictionary::new();
    cat.set("Type", Object::Name(b"Catalog".to_vec()));
    cat.set("Pages", Object::Reference(pages_id));
    let cat_id = doc.add_object(Object::Dictionary(cat));
    doc.trailer.set("Root", Object::Reference(cat_id));

    let runs = list_page_text_runs(&doc, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].text, "Visible");
    assert!((runs[0].x_pt - 70.0).abs() < 0.01);
    assert!((runs[0].y_pt - 140.0).abs() < 0.01);
    assert!((runs[0].font_size - 20.0).abs() < 0.01);

    // 2. Test ToUnicode + SFNT Format 4 cmap parsing + keyboard language completeness
    let tounicode = b"beginbfchar\n<0001> <0041>\nendbfchar\nbeginbfrange\n<0002> <001B> <0042>\nendbfrange\n";
    let parsed_tu = parse_tounicode_chars(tounicode);
    assert!(parsed_tu.contains(&'A') && parsed_tu.contains(&'Z'));

    // Minimal valid SFNT TTF with Format 4 cmap mapping ASCII 0x20..=0x7E
    let mut cmap_sub = Vec::new();
    cmap_sub.extend_from_slice(&4u16.to_be_bytes()); // format 4
    let sub_len = 32u16;
    cmap_sub.extend_from_slice(&sub_len.to_be_bytes());
    cmap_sub.extend_from_slice(&0u16.to_be_bytes()); // language
    cmap_sub.extend_from_slice(&4u16.to_be_bytes()); // segCountX2 = 4 (2 segments)
    cmap_sub.extend_from_slice(&4u16.to_be_bytes()); // searchRange
    cmap_sub.extend_from_slice(&1u16.to_be_bytes()); // entrySelector
    cmap_sub.extend_from_slice(&0u16.to_be_bytes()); // rangeShift
    cmap_sub.extend_from_slice(&0x007Eu16.to_be_bytes()); // endCode[0]
    cmap_sub.extend_from_slice(&0xFFFFu16.to_be_bytes()); // endCode[1]
    cmap_sub.extend_from_slice(&0u16.to_be_bytes()); // reservedPad
    cmap_sub.extend_from_slice(&0x0020u16.to_be_bytes()); // startCode[0]
    cmap_sub.extend_from_slice(&0xFFFFu16.to_be_bytes()); // startCode[1]
    cmap_sub.extend_from_slice(&(-31i16).to_be_bytes()); // idDelta[0]
    cmap_sub.extend_from_slice(&1i16.to_be_bytes()); // idDelta[1]
    cmap_sub.extend_from_slice(&0u16.to_be_bytes()); // idRangeOffset[0]
    cmap_sub.extend_from_slice(&0u16.to_be_bytes()); // idRangeOffset[1]

    let mut sfnt = Vec::new();
    sfnt.extend_from_slice(&[0x00, 0x01, 0x00, 0x00]); // TTF magic
    sfnt.extend_from_slice(&1u16.to_be_bytes()); // numTables
    sfnt.extend_from_slice(&[0u8; 6]);
    sfnt.extend_from_slice(b"cmap");
    sfnt.extend_from_slice(&0u32.to_be_bytes()); // checksum
    let cmap_table_off = 28u32;
    sfnt.extend_from_slice(&cmap_table_off.to_be_bytes());
    sfnt.extend_from_slice(&((12 + cmap_sub.len()) as u32).to_be_bytes());
    // cmap header (1 subtable at rel offset 12)
    sfnt.extend_from_slice(&0u16.to_be_bytes());
    sfnt.extend_from_slice(&1u16.to_be_bytes());
    sfnt.extend_from_slice(&3u16.to_be_bytes()); // Windows
    sfnt.extend_from_slice(&1u16.to_be_bytes()); // Unicode BMP
    sfnt.extend_from_slice(&12u32.to_be_bytes());
    sfnt.extend_from_slice(&cmap_sub);

    let sfnt_chars = parse_sfnt_cmap_codepoints(&sfnt).unwrap();
    let (langs, pct) = evaluate_keyboard_languages(&sfnt_chars);
    assert_eq!(pct, 100.0);
    assert!(langs.contains(&"Latin Basic (EN/ID)".to_string()));

    // 3. Test blank substitution for missing glyphs
    let mut partial: BTreeSet<char> = BTreeSet::new();
    for ch in ['H', 'e', 'l', 'o'] {
        partial.insert(ch);
    }
    let (filtered, missing) = filter_text_to_existing_glyphs("Hello World!", &partial);
    assert_eq!(filtered, "Hello  o l  ");
    assert_eq!(missing, vec!['W', 'r', 'd', '!']);
}

#[test]
fn merge_pdfs_combines_documents_and_images() {
    use pede_ef_core::ops::merge::{merge_pdfs, MergeInput};
    let doc = build_rich_fixture_pdf(1);
    let png_bytes = make_png_bytes(32, 24, [40, 120, 220, 255]);
    let merged = merge_pdfs(&[
        MergeInput::Document {
            doc: &doc,
            pages: Some(vec![0]),
        },
        MergeInput::ImageBytes {
            bytes: png_bytes,
            paper: Some(PaperSize::A4),
        },
    ])
    .unwrap();
    assert_eq!(merged.get_pages().len(), 2);
}

#[test]
fn watermark_extended_metadata_signatures_and_previous_revisions() {
    use pede_ef_core::ops::metadata::{
        detect_pdf_eof_revisions, extract_pdf_revision_bytes, format_pdf_date_human,
        human_to_pdf_date, read_catalog_attributes, write_catalog_attributes,
        PdfCatalogAttributes,
    };
    use pede_ef_core::ops::sign::{
        list_digital_signatures, read_catalog_signature_perms, remove_digital_signature,
        update_signature_metadata, write_catalog_signature_perms,
    };
    use pede_ef_core::ops::watermark::{
        apply_watermark, WatermarkAnchor, WatermarkSource, WatermarkSpec, WatermarkTiling,
    };

    let dir = temp_dir("v020_features");
    let mut doc = build_rich_fixture_pdf(2);

    // 1. Text Grid Behind-Content Watermark & Image Single-Anchor Watermark
    let wm_text = WatermarkSpec {
        source: WatermarkSource::Text {
            text: "CONFIDENTIAL".into(),
            font_name: "Helvetica-Bold".into(),
            font_size_pt: 42.0,
            color_rgb: [140, 140, 160],
        },
        scale: 1.1,
        angle_deg: 35.0,
        opacity: 0.25,
        tiling: WatermarkTiling::Grid {
            gap_x_pt: 220.0,
            gap_y_pt: 180.0,
            stagger_rows: true,
            margin_pt: 36.0,
        },
        behind_content: true,
    };
    assert_eq!(apply_watermark(&mut doc, &[0, 1], &wm_text).unwrap(), 2);

    let wm_img = WatermarkSpec {
        source: WatermarkSource::Image {
            image_bytes: make_png_bytes(24, 24, [20, 90, 220, 255]),
            base_width_pt: 100.0,
        },
        scale: 1.0,
        angle_deg: -15.0,
        opacity: 0.4,
        tiling: WatermarkTiling::Single {
            anchor: WatermarkAnchor::BottomRight,
            offset_x_pt: 20.0,
            offset_y_pt: 20.0,
        },
        behind_content: false,
    };
    assert_eq!(apply_watermark(&mut doc, &[0], &wm_img).unwrap(), 1);
    assert!(
        !list_page_images(&doc, 0).unwrap().is_empty(),
        "Image watermark should embed image XObject on page 0"
    );

    // Verify /ExtGState watermark opacity resource was registered on page 0
    let p0_id = *doc.get_pages().values().next().unwrap();
    let res_id_or_dict = doc.get_dictionary(p0_id).unwrap().get(b"Resources").unwrap();
    let has_extg = match res_id_or_dict {
        Object::Dictionary(d) => d.has(b"ExtGState"),
        Object::Reference(id) => doc.get_dictionary(*id).unwrap().has(b"ExtGState"),
        _ => false,
    };
    assert!(has_extg, "Expected /ExtGState entry for watermark opacity");

    // 2. Extended Metadata, Dates, Owner & Catalog Attributes
    assert_eq!(
        format_pdf_date_human("D:20261209153045Z"),
        "2026-12-09 15:30:45"
    );
    assert_eq!(
        human_to_pdf_date("2026-12-09 15:30:45"),
        "D:20261209153045Z"
    );
    let meta = PdfMetadata {
        title: Some("Extended Release".into()),
        owner: Some("Org Legal".into()),
        trapped: Some("False".into()),
        creation_date: Some(human_to_pdf_date("2026-12-09 10:00:00")),
        mod_date: Some(human_to_pdf_date("2026-12-09 12:00:00")),
        ..Default::default()
    };
    write_metadata(&mut doc, &meta).unwrap();
    let attrs = PdfCatalogAttributes {
        pdf_version: "1.7".into(),
        language: Some("en-US".into()),
        page_layout: Some("TwoColumnLeft".into()),
        page_mode: Some("UseOutlines".into()),
    };
    write_catalog_attributes(&mut doc, &attrs).unwrap();

    let meta_back = read_metadata(&doc);
    assert_eq!(meta_back.owner.as_deref(), Some("Org Legal"));
    assert_eq!(meta_back.trapped.as_deref(), Some("False"));
    let attrs_back = read_catalog_attributes(&doc);
    assert_eq!(attrs_back.pdf_version, "1.7");
    assert_eq!(attrs_back.language.as_deref(), Some("en-US"));
    assert_eq!(attrs_back.page_layout.as_deref(), Some("TwoColumnLeft"));
    assert_eq!(attrs_back.page_mode.as_deref(), Some("UseOutlines"));

    // 3. Catalog Signature (/Perms /DocMDP) & Embedded Signature Fields
    write_catalog_signature_perms(&mut doc, Some(2), Some(3)).unwrap();
    let perms = read_catalog_signature_perms(&doc);
    assert!(perms.has_perms);
    assert_eq!(perms.doc_mdp_access_permissions, Some(2));
    assert_eq!(perms.sig_flags, 3);

    add_signature(
        &mut doc,
        0,
        [72.0, 80.0, 160.0, 44.0],
        &SignatureAppearance::TypedText {
            text: "Alice".into(),
            color_rgb: [10, 30, 90],
        },
        &SignatureOptions {
            signer_name: "Alice".into(),
            reason: Some("Approval".into()),
            add_acroform_sig_field: true,
            ..Default::default()
        },
    )
    .unwrap();
    let sigs = list_digital_signatures(&doc);
    assert_eq!(sigs.len(), 1);
    update_signature_metadata(
        &mut doc,
        sigs[0].field_object_id,
        Some("Alice Updated"),
        Some("Final Review"),
        Some("Jakarta"),
        Some("alice@example.com"),
    )
    .unwrap();
    let sigs2 = list_digital_signatures(&doc);
    assert_eq!(sigs2[0].signer_name.as_deref(), Some("Alice Updated"));
    assert_eq!(sigs2[0].location.as_deref(), Some("Jakarta"));
    assert!(remove_digital_signature(&mut doc, sigs2[0].field_object_id).unwrap());
    assert!(list_digital_signatures(&doc).is_empty());

    // 4. Previous Incremental %%EOF Versions Detection & Recovery
    let base_path = dir.join("base_rev.pdf");
    let base_bytes = save_document_to_bytes(&mut doc).unwrap();
    fs::write(&base_path, &base_bytes).unwrap();

    let mut handle = PdfDocumentHandle::open_mmap(&base_path).unwrap();
    write_metadata(
        handle.ensure_loaded_doc().unwrap(),
        &PdfMetadata {
            title: Some("Incremental Rev 2".into()),
            ..meta_back
        },
    )
    .unwrap();
    let inc_path = dir.join("two_revs.pdf");
    export_document(&mut handle, &inc_path, ExportMode::OriginalContextIncremental).unwrap();

    let raw = fs::read(&inc_path).unwrap();
    let revs = detect_pdf_eof_revisions(&raw);
    assert!(revs.len() >= 2, "Expected >= 2 %%EOF revisions, got {}", revs.len());
    assert!(!revs[0].is_current);
    assert!(revs.last().unwrap().is_current);

    let rev1_bytes = extract_pdf_revision_bytes(&raw, revs[0].byte_end_offset);
    let rev1_doc = Document::load_mem(&rev1_bytes).unwrap();
    assert_eq!(
        read_metadata(&rev1_doc).title.as_deref(),
        Some("Extended Release")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn svg_import_raw_image_modes_and_code_classification() {
    // 1. Create blank single-page document
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let cid = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), Vec::new())));
    let mut p = Dictionary::new();
    p.set("Type", Object::Name(b"Page".to_vec()));
    p.set("Parent", Object::Reference(pages_id));
    p.set(
        "MediaBox",
        Object::Array(vec![0.into(), 0.into(), 612.into(), 792.into()]),
    );
    p.set("Contents", Object::Reference(cid));
    let p_id = doc.add_object(Object::Dictionary(p));
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(vec![Object::Reference(p_id)]));
    pages.set("Count", Object::Integer(1));
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let cat_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Catalog".to_vec()));
        d.set("Pages", Object::Reference(pages_id));
        d
    }));
    doc.trailer.set("Root", Object::Reference(cat_id));

    // 2. Import SVG vector artwork onto page
    let svg = r##"<svg width="120" height="80" viewBox="0 0 120 80">
        <rect x="10" y="10" width="100" height="60" fill="#ff0000" stroke="#0000ff" stroke-width="2"/>
        <circle cx="60" cy="40" r="18" fill="#00aa00"/>
    </svg>"##;
    let (vw, vh) = add_svg_to_page(
        &mut doc,
        0,
        svg,
        SvgPlacement {
            x_pt: 72.0,
            y_pt: 500.0,
            width_pt: None,
            height_pt: None,
        },
    )
    .unwrap();
    assert!((vw - 90.0).abs() < 1.0 && (vh - 60.0).abs() < 1.0);
    let vecs = list_page_vectors(&doc, 0).unwrap();
    assert!(vecs.len() >= 2, "Expected imported SVG shapes as PDF vector objects");

    // 3. Embed transparent RGBA PNG and verify Raw Unmasked vs White-BG Flattened extraction
    let mut img = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(8, 8);
    for y in 0..8 {
        for x in 0..8 {
            if x >= 2 && x <= 5 && y >= 2 && y <= 5 {
                img.put_pixel(x, y, Rgba([10, 40, 210, 255]));
            } else {
                // Transparent pixel carrying non-white underlying RGB color
                img.put_pixel(x, y, Rgba([200, 30, 30, 0]));
            }
        }
    }
    let mut png_bytes = Vec::new();
    image::codecs::png::PngEncoder::new(Cursor::new(&mut png_bytes))
        .write_image(&img, 8, 8, image::ExtendedColorType::Rgba8)
        .unwrap();
    add_image_to_page(
        &mut doc,
        0,
        &png_bytes,
        ImagePlacement {
            x_pt: 250.0,
            y_pt: 500.0,
            width_pt: 64.0,
            height_pt: 64.0,
            rotation_deg: 0.0,
        },
    )
    .unwrap();
    let imgs = list_page_images(&doc, 0).unwrap();
    assert_eq!(imgs.len(), 1);
    let raw_unmasked = extract_image_raw_unmasked(&doc, imgs[0].object_id).unwrap();
    let raw_decoded = image::load_from_memory(&raw_unmasked.bytes).unwrap().to_rgba8();
    // Raw unmasked preserves underlying red pixel in corner without alpha compositing
    assert_eq!(raw_decoded.get_pixel(0, 0).0[0], 200);

    let flat_white = extract_image_flattened_white(&doc, imgs[0].object_id).unwrap();
    let flat_decoded = image::load_from_memory(&flat_white.bytes).unwrap().to_rgba8();
    // Transparent corner composites cleanly to pure white [255, 255, 255]
    assert_eq!(flat_decoded.get_pixel(0, 0).0, [255, 255, 255, 255]);
    assert_eq!(flat_decoded.get_pixel(3, 3).0, [10, 40, 210, 255]);

    // 4. QR/barcode payload classification
    let (k, link) = classify_code_text("WIFI:S:OfficeNet;T:WPA;P:pass;;");
    assert_eq!(k, CodeContentKind::Wifi);
    assert!(link.is_none());
}
