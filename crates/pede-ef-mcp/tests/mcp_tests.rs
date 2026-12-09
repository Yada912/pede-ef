use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};
use pede_ef_core::ops::export::save_document_to_bytes;
use pede_ef_mcp::{
    AddTextBoxReq, AddWatermarkReq, ExportPageImageReq, ExportReq, FontInspectReq,
    GenerateFontSetReq, OpenPdfReq, PedeEfMcpServer, SetMetadataReq, TargetReq,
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
    assert_eq!(tools.len(), 37, "expected 37 MCP tools in v0.2.0, got {}", tools.len());
    for required in [
        "pdf_extract_font",
        "pdf_ocr_page",
        "pdf_add_watermark",
        "pdf_reorder_layers",
        "pdf_export_page_image",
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
    assert!(open_res.contains("\"page_count\": 1"));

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
    assert!(wm_res.contains("\"watermarked_pages\": 1"));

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
    assert!(img_res.contains("\"format\": \"webp\""));
    assert!(out_webp.is_file());

    let _ = fs::remove_dir_all(&dir);
}
