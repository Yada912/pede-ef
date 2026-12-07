use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};
use pede_ef_core::ops::export::save_document_to_bytes;
use pede_ef_render::{
    AlignEdge, HybridRenderer, ObjectStyleUpdate, ObjectTransform, RenderCache, ShapeKind,
    ShapeSpec, TileCacheKey, VisualObjectKind,
};

fn make_sample_pdf() -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let ops = vec![
        Operation::new("q", vec![]),
        Operation::new("rg", vec![Object::Real(0.9), Object::Real(0.2), Object::Real(0.2)]),
        Operation::new("re", vec![Object::Real(50.0), Object::Real(50.0), Object::Real(200.0), Object::Real(120.0)]),
        Operation::new("f", vec![]),
        Operation::new("Q", vec![]),
    ];
    let encoded = Content { operations: ops }.encode().unwrap();
    let cid = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), encoded)));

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

    save_document_to_bytes(&mut doc).unwrap()
}

#[test]
fn render_page_tile_thumbnail_and_lru_budget() {
    let pdf = make_sample_pdf();
    let renderer = HybridRenderer::new();
    let frame = renderer.render_page_bytes(&pdf, 0, 1.0).unwrap();
    assert!(frame.width > 100 && frame.height > 100);
    assert_eq!(frame.rgba.len(), (frame.width * frame.height * 4) as usize);

    let thumb = renderer.render_thumbnail_bytes(&pdf, 0, 128).unwrap();
    assert!(thumb.width <= 128 && thumb.height <= 128);

    let tile = renderer.render_tile_bytes(&pdf, 0, 2.0, [0, 0, 256, 256]).unwrap();
    assert!(tile.width > 0 && tile.height > 0);

    let mut cache = RenderCache::new(16, 8);
    let key = TileCacheKey {
        doc_revision: 1,
        page_index: 0,
        zoom_pct: 100,
        tile_rect: None,
    };
    cache.insert_tile(key.clone(), frame);
    assert!(cache.get_tile(&key).is_some());
    assert_eq!(cache.stats().tile_entries, 1);
}

fn make_text_and_path_pdf() -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    let mut f1 = Dictionary::new();
    f1.set("Type", Object::Name(b"Font".to_vec()));
    f1.set("Subtype", Object::Name(b"Type1".to_vec()));
    f1.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let f1_id = doc.add_object(Object::Dictionary(f1));

    let mut fonts = Dictionary::new();
    fonts.set("F1", Object::Reference(f1_id));
    let mut res = Dictionary::new();
    res.set("Font", Object::Dictionary(fonts));

    let ops = vec![
        Operation::new("q", vec![]),
        Operation::new("rg", vec![Object::Real(0.2), Object::Real(0.4), Object::Real(0.8)]),
        Operation::new(
            "re",
            vec![
                Object::Real(60.0),
                Object::Real(120.0),
                Object::Real(100.0),
                Object::Real(40.0),
            ],
        ),
        Operation::new("f", vec![]),
        Operation::new("Q", vec![]),
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec![Object::Name(b"F1".to_vec()), Object::Integer(16)]),
        Operation::new("Td", vec![Object::Real(100.0), Object::Real(500.0)]),
        Operation::new("Tj", vec![Object::string_literal("Hello World")]),
        Operation::new("Tr", vec![Object::Integer(3)]),
        Operation::new("Td", vec![Object::Real(0.0), Object::Real(-40.0)]),
        Operation::new("Tj", vec![Object::string_literal("Hidden OCR")]),
        Operation::new("ET", vec![]),
    ];
    let encoded = Content { operations: ops }.encode().unwrap();
    let cid = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), encoded)));

    let mut page = Dictionary::new();
    page.set("Type", Object::Name(b"Page".to_vec()));
    page.set("Parent", Object::Reference(pages_id));
    page.set("Resources", Object::Dictionary(res));
    page.set(
        "MediaBox",
        Object::Array(vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(612),
            Object::Integer(792),
        ]),
    );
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

    save_document_to_bytes(&mut doc).unwrap()
}

#[test]
fn inspect_visual_objects_original_font_edit_and_figma_transforms() {
    let pdf = make_text_and_path_pdf();
    let renderer = HybridRenderer::new();
    assert!(
        renderer.is_pdfium_active(),
        "vendor/pdfium/pdfium.dll must load during render_tests"
    );

    let layout = renderer.inspect_page_visual_objects(&pdf, 0).unwrap();
    let texts: Vec<_> = layout
        .objects
        .iter()
        .filter(|o| o.kind == VisualObjectKind::Text)
        .collect();
    assert_eq!(texts.len(), 1, "Invisible 3 Tr OCR text must be skipped");
    assert_eq!(texts[0].text.as_deref(), Some("Hello World"));
    assert!(texts[0].x_pt >= 95.0 && texts[0].x_pt <= 105.0);

    // Edit text keeping original font, replacing unsupported Cyrillic char with blank ' '
    let (edited_bytes, outcome) = renderer
        .edit_text_object_in_original_font(&pdf, 0, texts[0].object_index, "Hi!\u{0416}")
        .unwrap();
    assert_eq!(outcome.applied_text, "Hi! ");
    assert_eq!(outcome.missing_chars, vec!['\u{0416}']);
    assert!(outcome.used_original_font);

    let after_edit = renderer.inspect_page_visual_objects(&edited_bytes, 0).unwrap();
    let edited_text = after_edit
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Text)
        .unwrap();
    assert_eq!(edited_text.text.as_deref(), Some("Hi! "));

    // Figma transforms: Align Right, Translate, FlipHorizontal
    let path_obj = after_edit
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Path)
        .unwrap();
    let aligned_bytes = renderer
        .transform_page_object(&edited_bytes, 0, path_obj.object_index, ObjectTransform::Align(AlignEdge::Right))
        .unwrap();
    let aligned_layout = renderer.inspect_page_visual_objects(&aligned_bytes, 0).unwrap();
    let aligned_path = aligned_layout
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Path)
        .unwrap();
    assert!(
        (aligned_path.x_pt + aligned_path.width_pt - 612.0).abs() < 1.0,
        "Right align must place right edge at 612pt, got {}",
        aligned_path.x_pt + aligned_path.width_pt
    );

    let translated_bytes = renderer
        .transform_page_object(
            &aligned_bytes,
            0,
            aligned_path.object_index,
            ObjectTransform::Translate {
                dx_pt: -50.0,
                dy_pt: 25.0,
            },
        )
        .unwrap();
    let trans_layout = renderer
        .inspect_page_visual_objects(&translated_bytes, 0)
        .unwrap();
    let trans_path = trans_layout
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Path)
        .unwrap();
    assert!((trans_path.x_pt - (aligned_path.x_pt - 50.0)).abs() < 1.0);
    assert!((trans_path.y_pt - (aligned_path.y_pt + 25.0)).abs() < 1.0);

    let before_cx = trans_path.x_pt + trans_path.width_pt * 0.5;
    let flipped_bytes = renderer
        .transform_page_object(
            &translated_bytes,
            0,
            trans_path.object_index,
            ObjectTransform::FlipHorizontal,
        )
        .unwrap();
    let flip_layout = renderer.inspect_page_visual_objects(&flipped_bytes, 0).unwrap();
    let flip_path = flip_layout
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Path)
        .unwrap();
    let after_cx = flip_path.x_pt + flip_path.width_pt * 0.5;
    assert!((before_cx - after_cx).abs() < 1.0);
}

#[test]
fn shapes_group_style_transforms_and_cross_doc_paste() {
    let base_pdf = make_text_and_path_pdf();
    let other_pdf = make_sample_pdf();
    let renderer = HybridRenderer::new();

    // Add rectangle and ellipse shapes
    let with_rect = renderer
        .add_shape_object(
            &base_pdf,
            0,
            &ShapeSpec {
                kind: ShapeKind::Rect,
                x_pt: 200.0,
                y_pt: 300.0,
                width_pt: 120.0,
                height_pt: 60.0,
                fill_rgba: Some([10, 200, 120, 255]),
                stroke_rgba: Some([20, 30, 40, 255]),
                stroke_width_pt: 2.0,
            },
        )
        .unwrap();

    let layout = renderer.inspect_page_visual_objects(&with_rect, 0).unwrap();
    let paths: Vec<usize> = layout
        .objects
        .iter()
        .filter(|o| o.kind == VisualObjectKind::Path)
        .map(|o| o.object_index)
        .collect();
    assert!(paths.len() >= 2);

    // Recolor group of vector paths at once
    let recolored = renderer
        .set_objects_style(
            &with_rect,
            0,
            &paths,
            &ObjectStyleUpdate {
                fill_rgba: Some([240, 80, 30, 255]),
                fill_enabled: Some(true),
                stroke_rgba: Some([15, 25, 35, 255]),
                stroke_enabled: Some(true),
                stroke_width_pt: Some(3.0),
                font_size_pt: None,
            },
        )
        .unwrap();
    let recolored_layout = renderer.inspect_page_visual_objects(&recolored, 0).unwrap();
    for &pidx in &paths {
        let obj = recolored_layout
            .objects
            .iter()
            .find(|o| o.object_index == pidx)
            .unwrap();
        assert_eq!(obj.fill_rgba, Some([240, 80, 30, 255]));
        assert_eq!(obj.stroke_rgba, Some([15, 25, 35, 255]));
    }

    // Group translate
    let before_x = recolored_layout
        .objects
        .iter()
        .find(|o| o.object_index == paths[0])
        .unwrap()
        .x_pt;
    let moved = renderer
        .transform_page_objects(
            &recolored,
            0,
            &paths,
            ObjectTransform::Translate {
                dx_pt: 30.0,
                dy_pt: -15.0,
            },
        )
        .unwrap();
    let moved_layout = renderer.inspect_page_visual_objects(&moved, 0).unwrap();
    let after_x = moved_layout
        .objects
        .iter()
        .find(|o| o.object_index == paths[0])
        .unwrap()
        .x_pt;
    assert!((after_x - (before_x + 30.0)).abs() < 1.0);

    // Cross-document paste (copy all objects from moved onto other_pdf)
    let all_src: Vec<usize> = moved_layout.objects.iter().map(|o| o.object_index).collect();
    let other_before = renderer
        .inspect_page_visual_objects(&other_pdf, 0)
        .unwrap()
        .objects
        .len();
    let (pasted_pdf, inserted) = renderer
        .paste_objects_from_pdf(&other_pdf, 0, &moved, 0, &all_src, Some(150.0), Some(420.0))
        .unwrap();
    assert!(!inserted.is_empty());
    let other_after = renderer.inspect_page_visual_objects(&pasted_pdf, 0).unwrap();
    assert_eq!(other_after.objects.len(), other_before + inserted.len());

    // Grayscale print render sanity check
    let gray = renderer.render_page_at_dpi(&pasted_pdf, 0, 150, true).unwrap();
    assert!(gray.width > 100 && gray.height > 100);
    assert!(gray.rgba.chunks_exact(4).all(|px| px[0] == px[1] && px[1] == px[2]));
}
