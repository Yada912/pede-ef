use image::{ImageBuffer, ImageEncoder, Rgba};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};
use pede_ef_core::ops::export::save_document_to_bytes;
use pede_ef_core::ops::fonts::parse_sfnt_cmap_codepoints;
use pede_ef_core::ops::images::{add_image_to_page, ImagePlacement};
use pede_ef_core::ops::text::{add_text_box, TextAlign, TextBoxSpec};
use pede_ef_render::glyph_font::{generate_scanned_glyph_ttf, BinaryGlyph};
use pede_ef_render::{
    AlignEdge, HybridRenderer, ImageExtractMode, ObjectStyleUpdate, ObjectTransform, RenderCache,
    ShapeKind, ShapeSpec, TileCacheKey, VisualObjectKind,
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
                corner_radius_pt: 6.0,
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

#[test]
fn layer_reordering_all_image_exports_and_ocr_arrangement() {
    use pede_ef_render::{
        arrange_and_style_ocr_blocks, compute_layer_permutation, CachedFrame, LayerOrderOp,
        OcrWordBox, PageImageFormat, RawOcrLine,
    };

    // 1. Layer permutation math + live PDFium object Z-order reordering
    let (ord, new_sel) = compute_layer_permutation(4, &[1], LayerOrderOp::BringToFront);
    assert_eq!(ord, vec![0, 2, 3, 1]);
    assert_eq!(new_sel, vec![3]);
    let (ord_b, sel_b) = compute_layer_permutation(4, &[3], LayerOrderOp::SendBackward);
    assert_eq!(ord_b, vec![0, 1, 3, 2]);
    assert_eq!(sel_b, vec![2]);

    let pdf = make_text_and_path_pdf();
    let renderer = HybridRenderer::new();
    let layout = renderer.inspect_page_visual_objects(&pdf, 0).unwrap();
    assert!(layout.objects.len() >= 2);
    let bottom_idx = layout.objects[0].object_index;
    let bottom_kind = layout.objects[0].kind;
    let (reordered_pdf, moved_sel) = renderer
        .apply_layer_order(&pdf, 0, &[bottom_idx], LayerOrderOp::BringToFront)
        .unwrap();
    assert_eq!(moved_sel.len(), 1);
    let after_layout = renderer
        .inspect_page_visual_objects(&reordered_pdf, 0)
        .unwrap();
    let front_obj = after_layout
        .objects
        .iter()
        .find(|o| o.object_index == moved_sel[0])
        .unwrap();
    assert_eq!(front_obj.kind, bottom_kind);

    // 2. Page-to-Image exports across all 7 supported formats
    for &fmt in PageImageFormat::all() {
        let img_bytes = renderer
            .export_page_as_image_bytes(&reordered_pdf, 0, 72, fmt)
            .unwrap();
        assert!(
            !img_bytes.is_empty(),
            "Expected non-empty exported bytes for {:?}",
            fmt
        );
        let img_fmt = match fmt {
            PageImageFormat::Png => image::ImageFormat::Png,
            PageImageFormat::Jpeg => image::ImageFormat::Jpeg,
            PageImageFormat::WebP => image::ImageFormat::WebP,
            PageImageFormat::Bmp => image::ImageFormat::Bmp,
            PageImageFormat::Tiff => image::ImageFormat::Tiff,
            PageImageFormat::Ico => image::ImageFormat::Ico,
            PageImageFormat::Tga => image::ImageFormat::Tga,
        };
        let decoded = image::load_from_memory_with_format(&img_bytes, img_fmt).unwrap();
        assert!(decoded.width() > 50 && decoded.height() > 50);
    }

    // 3. OCR block column splitting, color sampling, and font matching
    let frame = CachedFrame {
        width: 800,
        height: 1000,
        rgba: vec![255; 800 * 1000 * 4],
        used_pdfium: false,
    };
    let raw_lines = vec![RawOcrLine {
        words: vec![
            OcrWordBox { text: "Left".into(), x_px: 60.0, y_px: 100.0, w_px: 45.0, h_px: 20.0 },
            OcrWordBox { text: "Col".into(), x_px: 112.0, y_px: 100.0, w_px: 35.0, h_px: 20.0 },
            // Wide horizontal gap -> separate column block
            OcrWordBox { text: "Right".into(), x_px: 460.0, y_px: 100.0, w_px: 55.0, h_px: 20.0 },
            OcrWordBox { text: "Col".into(), x_px: 522.0, y_px: 100.0, w_px: 35.0, h_px: 20.0 },
        ],
    }];
    let blocks = arrange_and_style_ocr_blocks(
        &raw_lines,
        &frame,
        612.0,
        792.0,
        (0.0, 0.0),
        &["TimesNewRoman".into()],
    );
    assert_eq!(blocks.len(), 2, "Wide column gap should split into 2 blocks");
    assert_eq!(blocks[0].text, "Left Col");
    assert_eq!(blocks[1].text, "Right Col");
    assert!(
        blocks[0].font_name.contains("Times"),
        "expected Times font match, got {}",
        blocks[0].font_name
    );
    let mono_blocks = arrange_and_style_ocr_blocks(
        &raw_lines,
        &frame,
        612.0,
        792.0,
        (0.0, 0.0),
        &["CourierNew".into()],
    );
    assert!(mono_blocks[0].font_name.contains("Courier"));
}

#[test]
fn shapes_font_switching_raw_images_and_scanned_glyph_ttf() {
    let renderer = HybridRenderer::new();
    if !renderer.is_pdfium_active() {
        return;
    }

    // 1. Add all 11 ShapeKinds
    let mut bytes = make_sample_pdf();
    let initial_count = renderer.inspect_page_visual_objects(&bytes, 0).unwrap().objects.len();
    for (idx, &kind) in ShapeKind::all().iter().enumerate() {
        let spec = ShapeSpec {
            kind,
            x_pt: 40.0 + (idx % 4) as f64 * 120.0,
            y_pt: 200.0 + (idx / 4) as f64 * 90.0,
            width_pt: 80.0,
            height_pt: 55.0,
            fill_rgba: Some([30, 120, 240, 255]),
            stroke_rgba: Some([10, 20, 40, 255]),
            stroke_width_pt: 1.5,
            corner_radius_pt: 10.0,
        };
        bytes = renderer.add_shape_object(&bytes, 0, &spec).unwrap();
    }
    let after_shapes = renderer.inspect_page_visual_objects(&bytes, 0).unwrap();
    assert!(
        after_shapes.objects.len() >= initial_count + ShapeKind::all().len(),
        "Expected all {} shapes added",
        ShapeKind::all().len()
    );

    // 2. Add text box, synthesize a real glyph .ttf from scanned bitmaps, validate cmap, and switch font
    let mut glyphs = std::collections::BTreeMap::new();
    glyphs.insert(
        'A',
        BinaryGlyph {
            width: 8,
            height: 10,
            mask: vec![true; 80],
            descent_ratio: 0.0,
        },
    );
    glyphs.insert(
        'B',
        BinaryGlyph {
            width: 8,
            height: 10,
            mask: vec![true; 80],
            descent_ratio: 0.0,
        },
    );
    let synth = generate_scanned_glyph_ttf(&glyphs, "PedeScanTest").unwrap();
    let codepoints = parse_sfnt_cmap_codepoints(&synth.ttf_bytes).unwrap();
    assert!(codepoints.contains(&'A') && codepoints.contains(&'B'));

    let mut doc = Document::load_mem(&bytes).unwrap();
    add_text_box(
        &mut doc,
        0,
        &TextBoxSpec {
            x_pt: 60.0,
            y_pt: 620.0,
            width_pt: 220.0,
            height_pt: 40.0,
            text: "AB".into(),
            font_name: "Helvetica".into(),
            font_size: 16.0,
            color_rgb: [0, 0, 0],
            bg_color_rgb: None,
            border_color_rgb: None,
            rotation_deg: 0.0,
            align: TextAlign::Left,
        },
    )
    .unwrap();
    let mut img = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(8, 8);
    for y in 0..8 {
        for x in 0..8 {
            let alpha = if x >= 2 && x <= 5 && y >= 2 && y <= 5 { 255 } else { 0 };
            img.put_pixel(x, y, Rgba([25, 160, 80, alpha]));
        }
    }
    let mut png_bytes = Vec::new();
    image::codecs::png::PngEncoder::new(std::io::Cursor::new(&mut png_bytes))
        .write_image(&img, 8, 8, image::ExtendedColorType::Rgba8)
        .unwrap();
    add_image_to_page(
        &mut doc,
        0,
        &png_bytes,
        ImagePlacement {
            x_pt: 320.0,
            y_pt: 600.0,
            width_pt: 64.0,
            height_pt: 64.0,
            rotation_deg: 0.0,
        },
    )
    .unwrap();
    let bytes_with_extras = save_document_to_bytes(&mut doc).unwrap();

    let inspected = renderer.inspect_page_visual_objects(&bytes_with_extras, 0).unwrap();
    let text_idx = inspected
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Text)
        .expect("Expected text object")
        .object_index;

    // Switch text object font to standard Courier AND custom synthesized TTF
    let bytes_courier = renderer
        .change_text_objects_font(&bytes_with_extras, 0, &[text_idx], "Courier-Bold", None)
        .unwrap();
    let after_courier = renderer
        .inspect_page_visual_objects(&bytes_courier, 0)
        .unwrap();
    let courier_text_idx = after_courier
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Text)
        .expect("Expected text object after switching to Courier-Bold")
        .object_index;
    let bytes_custom_font = renderer
        .change_text_objects_font(
            &bytes_courier,
            0,
            &[courier_text_idx],
            "PedeScanTest",
            Some(&synth.ttf_bytes),
        )
        .unwrap();
    let after_font = renderer
        .inspect_page_visual_objects(&bytes_custom_font, 0)
        .unwrap();
    assert!(after_font
        .objects
        .iter()
        .any(|o| o.kind == VisualObjectKind::Text));

    // Extract visual image across all 3 modes
    let img_idx = after_font
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Image)
        .expect("Expected image object")
        .object_index;
    let raw = renderer
        .extract_visual_image(&bytes_custom_font, 0, img_idx, ImageExtractMode::RawOriginal)
        .unwrap();
    let trans = renderer
        .extract_visual_image(
            &bytes_custom_font,
            0,
            img_idx,
            ImageExtractMode::ProcessedTransparent,
        )
        .unwrap();
    let white = renderer
        .extract_visual_image(
            &bytes_custom_font,
            0,
            img_idx,
            ImageExtractMode::ProcessedWhiteBg,
        )
        .unwrap();
    assert!(!raw.bytes.is_empty());
    assert!(trans.has_transparency);
    assert!(!white.has_transparency);
}

#[test]
fn moving_clipped_object_does_not_crop_pixels() {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let ops = vec![
        Operation::new("q", vec![]),
        Operation::new(
            "re",
            vec![
                Object::Real(20.0),
                Object::Real(20.0),
                Object::Real(40.0),
                Object::Real(40.0),
            ],
        ),
        Operation::new("W", vec![]),
        Operation::new("n", vec![]),
        Operation::new(
            "rg",
            vec![Object::Real(0.95), Object::Real(0.1), Object::Real(0.1)],
        ),
        Operation::new(
            "re",
            vec![
                Object::Real(20.0),
                Object::Real(20.0),
                Object::Real(40.0),
                Object::Real(40.0),
            ],
        ),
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
            Object::Integer(200),
            Object::Integer(200),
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
    let pdf = save_document_to_bytes(&mut doc).unwrap();

    let renderer = HybridRenderer::new();
    let inspected = renderer.inspect_page_visual_objects(&pdf, 0).unwrap();
    let path_idx = inspected
        .objects
        .iter()
        .find(|o| o.kind == VisualObjectKind::Path)
        .expect("Expected clipped path object")
        .object_index;

    let moved = renderer
        .transform_page_objects(
            &pdf,
            0,
            &[path_idx],
            ObjectTransform::Translate {
                dx_pt: 90.0,
                dy_pt: 50.0,
            },
        )
        .unwrap();

    let frame = renderer.render_page_at_dpi(&moved, 0, 72, false).unwrap();
    if renderer.is_pdfium_active() {
        // Moved rect covers x: 110..150, y_pt: 70..110 => image y = 90..130 (bottom-up flip)
        let cx = ((130 * frame.width as usize) / 200).min(frame.width as usize - 1);
        let cy = ((110 * frame.height as usize) / 200).min(frame.height as usize - 1);
        let off = (cy * frame.width as usize + cx) * 4;
        let [r, g, b, _] = [
            frame.rgba[off],
            frame.rgba[off + 1],
            frame.rgba[off + 2],
            frame.rgba[off + 3],
        ];
        assert!(
            r > 180 && g < 80 && b < 80,
            "expected moved clipped red square pixels to remain visible, got rgba=({r},{g},{b})"
        );
    }
}

#[test]
fn reordering_layers_preserves_object_colors() {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let ops = vec![
        Operation::new("q", vec![]),
        Operation::new(
            "rg",
            vec![Object::Real(0.92), Object::Real(0.12), Object::Real(0.12)],
        ),
        Operation::new(
            "re",
            vec![
                Object::Real(20.0),
                Object::Real(120.0),
                Object::Real(40.0),
                Object::Real(40.0),
            ],
        ),
        Operation::new("f", vec![]),
        Operation::new("Q", vec![]),
        Operation::new("q", vec![]),
        Operation::new(
            "rg",
            vec![Object::Real(0.12), Object::Real(0.25), Object::Real(0.92)],
        ),
        Operation::new(
            "re",
            vec![
                Object::Real(120.0),
                Object::Real(40.0),
                Object::Real(40.0),
                Object::Real(40.0),
            ],
        ),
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
            Object::Integer(200),
            Object::Integer(200),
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
    let pdf = save_document_to_bytes(&mut doc).unwrap();

    let renderer = HybridRenderer::new();
    let inspected = renderer.inspect_page_visual_objects(&pdf, 0).unwrap();
    let mut indices: Vec<usize> = inspected.objects.iter().map(|o| o.object_index).collect();
    assert!(indices.len() >= 2);
    indices.reverse();

    let reordered = renderer.reorder_page_objects(&pdf, 0, &indices).unwrap();
    let frame = renderer
        .render_page_at_dpi(&reordered, 0, 72, false)
        .unwrap();
    if renderer.is_pdfium_active() {
        let rx = (40 * frame.width as usize) / 200;
        let ry = (60 * frame.height as usize) / 200;
        let roff = (ry * frame.width as usize + rx) * 4;
        assert!(
            frame.rgba[roff] > 180 && frame.rgba[roff + 2] < 80,
            "red rect color drifted after reorder: ({},{},{})",
            frame.rgba[roff],
            frame.rgba[roff + 1],
            frame.rgba[roff + 2]
        );

        let bx = (140 * frame.width as usize) / 200;
        let by = (140 * frame.height as usize) / 200;
        let boff = (by * frame.width as usize + bx) * 4;
        assert!(
            frame.rgba[boff + 2] > 180 && frame.rgba[boff] < 80,
            "blue rect color drifted after reorder: ({},{},{})",
            frame.rgba[boff],
            frame.rgba[boff + 1],
            frame.rgba[boff + 2]
        );
    }
}
