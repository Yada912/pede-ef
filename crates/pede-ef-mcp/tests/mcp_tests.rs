use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};
use pede_ef_core::ops::export::save_document_to_bytes;
use pede_ef_mcp::{
    AddShapeReq, AddSvgReq, AddTextBoxReq, AddWatermarkReq, BatchOp, BatchReq, ExportPageImageReq,
    ExportReq, FindReq, FontInspectReq, GenerateFontSetReq, GuideReq, InspectVisualReq,
    MeasureReq, OpenPdfReq, PedeEfMcpServer, ReplaceReq, ScanCodesReq, SetMetadataReq, TargetReq,
};
use rmcp::handler::server::wrapper::Parameters;
use std::fs;

fn build_pdf_file(path: &std::path::Path) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut f = Dictionary::new();
    f.set("Type", Object::Name(b"Font".to_vec()));
    f.set("Subtype", Object::Name(b"Type1".to_vec()));
    f.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    f.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
    let fid = doc.add_object(Object::Dictionary(f));

    let ops = vec![
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec![Object::Name(b"F1".to_vec()), Object::Real(12.0)]),
        Operation::new("Td", vec![Object::Real(72.0), Object::Real(700.0)]),
        Operation::new("Tj", vec![lopdf::text_string("Hello MCP")]),
        Operation::new("ET", vec![]),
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

    let bytes = save_document_to_bytes(&mut doc).unwrap();
    fs::write(path, bytes).unwrap();
}

#[tokio::test]
async fn mcp_router_lists_all_tools_and_runs_end_to_end() {
    let dir = std::env::temp_dir().join(format!("pede_ef_mcp_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let pdf_path = dir.join("sample.pdf");
    build_pdf_file(&pdf_path);

    let server = PedeEfMcpServer::new();
    let tools = server.tool_router.list_all();
    assert_eq!(tools.len(), 49, "expected 49 MCP tools in v0.3.0, got {}", tools.len());
    for required in [
        "pdf_extract_font",
        "pdf_ocr_page",
        "pdf_add_watermark",
        "pdf_reorder_layers",
        "pdf_export_page_image",
        "pdf_guide",
        "pdf_inspect_visual",
        "pdf_find",
        "pdf_replace",
        "pdf_add_shape",
        "pdf_add_svg",
        "pdf_change_text_font",
        "pdf_transform_objects",
        "pdf_extract_image_mode",
        "pdf_scan_codes",
        "pdf_measure",
        "pdf_batch",
    ] {
        assert!(
            tools.iter().any(|t| t.name == required),
            "expected {required} MCP tool to be registered"
        );
    }

    let p_str = pdf_path.to_string_lossy().into_owned();
    let open_res = server
        .pdf_open(Parameters(OpenPdfReq {
            path: p_str.clone(),
            session_id: Some("doc1".into()),
        }))
        .await
        .unwrap();
    // Compact single-line JSON output (no pretty indentation whitespace) saves tokens
    assert!(!open_res.contains('\n'), "MCP output should be compact single-line JSON");
    assert!(open_res.contains("\"page_count\":1"));

    let guide_res = server
        .pdf_guide(Parameters(GuideReq {
            category: Some("batch".into()),
        }))
        .await
        .unwrap();
    assert!(guide_res.contains("workflow") && guide_res.contains("coords"));

    let inspect_res = server
        .pdf_inspect(Parameters(TargetReq {
            target: "doc1".into(),
        }))
        .await
        .unwrap();
    assert!(inspect_res.contains("page_count"));

    let font_res = server
        .pdf_inspect_fonts(Parameters(FontInspectReq {
            target: "doc1".into(),
            page_index: None,
        }))
        .await
        .unwrap();
    assert!(font_res.contains("Helvetica"));

    let font_pack_dir = dir.join("font_pack");
    let pack_res = server
        .pdf_generate_font_set(Parameters(GenerateFontSetReq {
            target: "doc1".into(),
            output_dir: font_pack_dir.to_string_lossy().into_owned(),
            page_index: None,
        }))
        .await
        .unwrap();
    assert!(pack_res.contains("font_searcher_handoff.html"));

    server
        .pdf_add_text_box(Parameters(AddTextBoxReq {
            target: "doc1".into(),
            page_index: 0,
            x_pt: 72.0,
            y_pt: 500.0,
            width_pt: 200.0,
            height_pt: 40.0,
            text: "MCP Added Note".into(),
            font_name: None,
            font_size: Some(11.0),
            color_rgb: None,
            align: None,
            rotation_deg: None,
            output_path: None,
        }))
        .await
        .unwrap();

    server
        .pdf_set_metadata(Parameters(SetMetadataReq {
            target: "doc1".into(),
            title: Some("MCP Edited".into()),
            author: Some("Agent".into()),
            subject: None,
            keywords: None,
            creator: None,
            producer: None,
            custom: None,
            output_path: None,
        }))
        .await
        .unwrap();

    let out_pdf = dir.join("out.pdf");
    let exp_res = server
        .pdf_export(Parameters(ExportReq {
            target: "doc1".into(),
            output_path: out_pdf.to_string_lossy().into_owned(),
            mode: Some("incremental".into()),
        }))
        .await
        .unwrap();
    assert!(exp_res.contains("OriginalContextIncremental"));
    assert!(out_pdf.is_file());

    // Add customizable watermark via MCP tool
    let wm_res = server
        .pdf_add_watermark(Parameters(AddWatermarkReq {
            target: "doc1".into(),
            pages: Some(vec![0]),
            text: Some("DRAFT".into()),
            font_name: None,
            font_size_pt: Some(40.0),
            color_rgb: Some([120, 120, 140]),
            image_path: None,
            image_width_pt: None,
            scale: Some(1.0),
            angle_deg: Some(30.0),
            opacity: Some(0.25),
            tiling_mode: Some("grid".into()),
            anchor: None,
            offset_x_pt: None,
            offset_y_pt: None,
            gap_x_pt: Some(220.0),
            gap_y_pt: Some(180.0),
            stagger_rows: Some(true),
            margin_pt: Some(36.0),
            behind_content: Some(true),
            output_path: None,
        }))
        .await
        .unwrap();
    assert!(wm_res.contains("\"watermarked_pages\":1"));

    // Export page 0 as WebP image via MCP tool
    let out_webp = dir.join("page0.webp");
    let img_res = server
        .pdf_export_page_image(Parameters(ExportPageImageReq {
            target: "doc1".into(),
            page_index: 0,
            output_path: out_webp.to_string_lossy().into_owned(),
            format: Some("webp".into()),
            dpi: Some(96),
        }))
        .await
        .unwrap();
    assert!(img_res.contains("\"format\":\"webp\""));
    assert!(out_webp.is_file());

    // Add SVG + Shape + Batch ops + Measure + Find + Visual Inspect + QR scan check
    let svg_res = server
        .pdf_add_svg(Parameters(AddSvgReq {
            target: "doc1".into(),
            page_index: 0,
            svg_path: None,
            svg_markup: Some("<svg width=\"80\" height=\"40\"><rect x=\"0\" y=\"0\" width=\"80\" height=\"40\" fill=\"#2288ff\"/></svg>".into()),
            x_pt: 72.0,
            y_pt: 300.0,
            width_pt: None,
            height_pt: None,
            output_path: None,
        }))
        .await
        .unwrap();
    assert!(svg_res.contains("width_pt"));

    let shape_res = server
        .pdf_add_shape(Parameters(AddShapeReq {
            target: "doc1".into(),
            page_index: 0,
            shape_kind: "rounded_rect".into(),
            x_pt: 200.0,
            y_pt: 300.0,
            width_pt: 90.0,
            height_pt: 45.0,
            fill_rgba: Some([20, 140, 220, 255]),
            stroke_rgba: None,
            stroke_width_pt: Some(1.5),
            corner_radius_pt: Some(8.0),
            output_path: None,
        }))
        .await
        .unwrap();
    assert!(shape_res.contains("rounded_rect"));

    let batch_res = server
        .pdf_batch(Parameters(BatchReq {
            target: "doc1".into(),
            ops: vec![
                BatchOp::SetMetadata {
                    title: Some("Batched Title".into()),
                    author: None,
                    subject: None,
                    keywords: None,
                },
                BatchOp::AddLink {
                    page_index: 0,
                    rect: [72.0, 300.0, 152.0, 340.0],
                    uri: Some("https://example.org".into()),
                    goto_page: None,
                },
            ],
            output_path: None,
        }))
        .await
        .unwrap();
    assert!(batch_res.contains("\"executed_ops\":2"));

    let meas_res = server
        .pdf_measure(Parameters(MeasureReq {
            target: None,
            page_index: None,
            p1_pt: Some([0.0, 0.0]),
            p2_pt: Some([72.0, 0.0]),
            object_index_a: None,
            object_index_b: None,
            unit: Some("mm".into()),
        }))
        .await
        .unwrap();
    let mv: serde_json::Value = serde_json::from_str(&meas_res).unwrap();
    assert!((mv["distance"].as_f64().unwrap() - 25.4).abs() < 1e-4);
    assert!((mv["distance_px_96dpi"].as_f64().unwrap() - 96.0).abs() < 1e-4);

    let vis_res = server
        .pdf_inspect_visual(Parameters(InspectVisualReq {
            target: "doc1".into(),
            page_index: 0,
            kind: Some("text".into()),
            offset: Some(0),
            limit: Some(5),
        }))
        .await
        .unwrap();
    assert!(vis_res.contains("objects"));

    let find_res = server
        .pdf_find(Parameters(FindReq {
            target: "doc1".into(),
            target_kind: Some("text".into()),
            match_mode: Some("content".into()),
            query: Some("Hello".into()),
            case_sensitive: Some(false),
            font_filter: None,
            size_min: None,
            size_max: None,
            color_rgb: None,
            image_signature: None,
            pages: Some(vec![0]),
            limit: Some(10),
        }))
        .await
        .unwrap();
    assert!(find_res.contains("matches"));

    let rep_res = server
        .pdf_replace(Parameters(ReplaceReq {
            target: "doc1".into(),
            target_kind: "text".into(),
            match_mode: Some("content".into()),
            query: Some("Hello MCP".into()),
            case_sensitive: Some(true),
            font_filter: None,
            size_min: None,
            size_max: None,
            color_filter: None,
            image_signature: None,
            pages: Some(vec![0]),
            new_text: Some("Updated MCP".into()),
            new_font_name: None,
            new_color_rgb: None,
            replacement_image_path: None,
            delete_matches: None,
            output_path: None,
        }))
        .await
        .unwrap();
    assert!(rep_res.contains("modified_count"));

    let scan_res = server
        .pdf_scan_codes(Parameters(ScanCodesReq {
            target: "doc1".into(),
            page_index: 0,
            object_index: None,
            crop_rect_pt: None,
            dpi: Some(150),
        }))
        .await
        .unwrap();
    assert!(scan_res.contains("codes"));

    let _ = fs::remove_dir_all(&dir);
}
