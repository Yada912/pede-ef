use base64::Engine as _;
use pede_ef_core::ops::export::{export_document, save_document_to_bytes, ExportMode};
use pede_ef_core::ops::fonts::{extract_font_binary, generate_font_set_package, inspect_fonts};
use pede_ef_core::ops::images::{
    add_image_to_page, extract_image_original, insert_images_as_pages, list_page_images,
    remove_image_from_page, ImagePlacement,
};
use pede_ef_core::ops::links::{add_link, list_page_links, remove_link, update_link, LinkTarget};
use pede_ef_core::ops::merge::{merge_pdfs, MergeInput, MergeSourceSpec};
use pede_ef_core::ops::metadata::{read_metadata, write_metadata};
use pede_ef_core::ops::pages::{
    delete_pages, extract_pages, reorder_pages, resize_pages, rotate_pages, set_orientation,
    Orientation, PaperSize, ResizeMode,
};
use pede_ef_core::ops::sign::{add_signature, SignatureAppearance, SignatureOptions};
use pede_ef_core::ops::text::{add_text_box, edit_text_run, list_page_text_runs, TextAlign, TextBoxSpec};
use pede_ef_core::ops::vectors::{export_page_vector_by_index_to_svg, list_page_vectors};
use pede_ef_core::ops::watermark::{apply_watermark, WatermarkAnchor, WatermarkSource, WatermarkSpec, WatermarkTiling};
use pede_ef_core::{atomic_write, PdfDocumentHandle, SafeProject};
use pede_ef_render::{HybridRenderer, LayerOrderOp, OcrOptions, PageImageFormat};
use rmcp::handler::server::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct PedeEfMcpServer {
    sessions: Arc<RwLock<HashMap<String, PdfDocumentHandle>>>,
    pub tool_router: ToolRouter<Self>,
}

impl Default for PedeEfMcpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl PedeEfMcpServer {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            tool_router: Self::tool_router(),
        }
    }

    async fn with_doc_mut<F, T>(&self, target: &str, f: F) -> Result<T, String>
    where
        F: FnOnce(&mut PdfDocumentHandle) -> Result<T, String>,
    {
        let mut sessions = self.sessions.write().await;
        if let Some(handle) = sessions.get_mut(target) {
            return f(handle);
        }
        drop(sessions);
        let mut temp = PdfDocumentHandle::open_mmap(Path::new(target)).map_err(|e| e.to_string())?;
        f(&mut temp)
    }

    async fn with_doc_and_save<F, T>(&self, target: &str, out_path: Option<&str>, f: F) -> Result<T, String>
    where
        F: FnOnce(&mut PdfDocumentHandle) -> Result<T, String>,
    {
        let mut sessions = self.sessions.write().await;
        if let Some(handle) = sessions.get_mut(target) {
            let res = f(handle)?;
            if let Some(out) = out_path {
                export_document(handle, Path::new(out), ExportMode::OriginalContextIncremental)
                    .map_err(|e| e.to_string())?;
            }
            return Ok(res);
        }
        drop(sessions);
        let mut handle = PdfDocumentHandle::open_mmap(Path::new(target)).map_err(|e| e.to_string())?;
        let res = f(&mut handle)?;
        if let Some(out) = out_path {
            export_document(&mut handle, Path::new(out), ExportMode::OriginalContextIncremental)
                .map_err(|e| e.to_string())?;
        }
        Ok(res)
    }
}

fn ok_json<T: Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_string_pretty(v).map_err(|e| e.to_string())
}

fn parse_paper(name: &str, custom_w: Option<f64>, custom_h: Option<f64>) -> Result<PaperSize, String> {
    match name.to_ascii_lowercase().as_str() {
        "a4" => Ok(PaperSize::A4),
        "a3" => Ok(PaperSize::A3),
        "a5" => Ok(PaperSize::A5),
        "letter" => Ok(PaperSize::Letter),
        "legal" => Ok(PaperSize::Legal),
        "tabloid" => Ok(PaperSize::Tabloid),
        "custom" => Ok(PaperSize::Custom {
            width_pt: custom_w.ok_or("custom paper requires width_pt")?,
            height_pt: custom_h.ok_or("custom paper requires height_pt")?,
        }),
        other => Err(format!("unknown paper size '{other}'")),
    }
}

fn parse_resize_mode(name: Option<&str>) -> ResizeMode {
    match name.unwrap_or("fit").to_ascii_lowercase().as_str() {
        "fill_crop" | "crop" => ResizeMode::FillCrop,
        "stretch" => ResizeMode::Stretch,
        "center" | "center_keep_scale" => ResizeMode::CenterKeepScale,
        _ => ResizeMode::Fit,
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OpenPdfReq {
    /// File path to the PDF to memory-map and open into a persistent session.
    pub path: String,
    /// Optional custom session ID; defaults to the file path.
    pub session_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TargetReq {
    /// Open session ID or file path to a PDF.
    pub target: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MergeSourceArg {
    pub path: String,
    /// Optional 0-based page indices in exact desired order.
    pub pages: Option<Vec<usize>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MergeReq {
    pub sources: Vec<MergeSourceArg>,
    pub output_path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReorderPagesReq {
    pub target: String,
    /// New 0-based page order (supports moving, duplicating, or subsetting).
    pub new_order: Vec<usize>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeletePagesReq {
    pub target: String,
    pub pages: Vec<usize>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExtractPagesReq {
    pub target: String,
    pub pages: Vec<usize>,
    pub output_path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RotatePagesReq {
    pub target: String,
    pub pages: Vec<usize>,
    pub delta_degrees: i32,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetOrientationReq {
    pub target: String,
    pub pages: Vec<usize>,
    /// "portrait" or "landscape"
    pub orientation: String,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ResizePagesReq {
    pub target: String,
    pub pages: Vec<usize>,
    /// "A4", "A3", "A5", "Letter", "Legal", "Tabloid", or "Custom"
    pub paper_size: String,
    pub width_pt: Option<f64>,
    pub height_pt: Option<f64>,
    /// "fit", "fill_crop", "stretch", or "center_keep_scale"
    pub mode: Option<String>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PageTargetReq {
    pub target: String,
    pub page_index: usize,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExtractImageReq {
    pub target: String,
    pub object_id: (u32, u16),
    /// If provided, writes raw original image file here; otherwise returns base64 in JSON.
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddImageReq {
    pub target: String,
    pub page_index: usize,
    pub image_path: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation_deg: Option<f64>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoveImageReq {
    pub target: String,
    pub page_index: usize,
    pub xobject_name: String,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ImagesToPagesReq {
    pub target: String,
    pub image_paths: Vec<String>,
    pub insert_at: usize,
    pub fit_paper: Option<String>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExtractVectorSvgReq {
    pub target: String,
    pub page_index: usize,
    pub vector_index: usize,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FontInspectReq {
    pub target: String,
    pub page_index: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GenerateFontSetReq {
    pub target: String,
    pub output_dir: String,
    pub page_index: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExtractFontReq {
    pub target: String,
    /// Font `base_font` or `alias` name (case-insensitive substring match supported).
    pub font_name: String,
    pub page_index: Option<usize>,
    /// Optional output path (.ttf/.otf). If omitted, returns base64 in JSON.
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EditTextReq {
    pub target: String,
    pub page_index: usize,
    pub run_index: usize,
    pub new_text: String,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddTextBoxReq {
    pub target: String,
    pub page_index: usize,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub text: String,
    pub font_name: Option<String>,
    pub font_size: Option<f64>,
    pub color_rgb: Option<[u8; 3]>,
    pub align: Option<String>,
    pub rotation_deg: Option<f64>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddLinkReq {
    pub target: String,
    pub page_index: usize,
    pub rect: [f64; 4],
    pub uri: Option<String>,
    pub goto_page: Option<usize>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EditLinkReq {
    pub target: String,
    pub page_index: usize,
    pub link_object_id: (u32, u16),
    pub new_rect: Option<[f64; 4]>,
    pub new_uri: Option<String>,
    pub new_goto_page: Option<usize>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoveLinkReq {
    pub target: String,
    pub page_index: usize,
    pub link_object_id: (u32, u16),
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddSignatureReq {
    pub target: String,
    pub page_index: usize,
    pub rect: [f64; 4],
    pub signer_name: String,
    pub typed_text: Option<String>,
    pub image_path: Option<String>,
    pub reason: Option<String>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetMetadataReq {
    pub target: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub custom: Option<BTreeMap<String, String>>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExportReq {
    pub target: String,
    pub output_path: String,
    /// "incremental" (preserves original context bytes) or "clean_repack"
    pub mode: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SaveProjectReq {
    pub target: String,
    pub project_dir: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LoadProjectReq {
    pub project_dir: String,
    pub session_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OcrPageReq {
    pub target: String,
    pub page_index: usize,
    pub language: Option<String>,
    pub dpi: Option<u32>,
    /// Cover original raster behind arranged editable text boxes (default true).
    pub replace_background: Option<bool>,
    /// Apply recognized editable text blocks back into the PDF / output_path (default true).
    pub apply_to_pdf: Option<bool>,
    pub crop_rect_pt: Option<[f64; 4]>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddWatermarkReq {
    pub target: String,
    /// Optional 0-based page indices; omit or pass empty array to apply to all pages.
    pub pages: Option<Vec<usize>>,
    /// Text watermark string (provide either `text` or `image_path`).
    pub text: Option<String>,
    pub font_name: Option<String>,
    pub font_size_pt: Option<f64>,
    pub color_rgb: Option<[u8; 3]>,
    /// Image file path for image watermark.
    pub image_path: Option<String>,
    pub image_width_pt: Option<f64>,
    pub scale: Option<f64>,
    pub angle_deg: Option<f64>,
    pub opacity: Option<f64>,
    /// "grid" (tiled across page) or "single" (default: "grid").
    pub tiling_mode: Option<String>,
    /// Anchor when tiling_mode == "single": center, top_left, top_right, bottom_left, bottom_right.
    pub anchor: Option<String>,
    pub offset_x_pt: Option<f64>,
    pub offset_y_pt: Option<f64>,
    pub gap_x_pt: Option<f64>,
    pub gap_y_pt: Option<f64>,
    pub stagger_rows: Option<bool>,
    pub margin_pt: Option<f64>,
    pub behind_content: Option<bool>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReorderLayersReq {
    pub target: String,
    pub page_index: usize,
    /// Visual object indices to move (0 = backmost, len-1 = frontmost).
    pub object_indices: Vec<usize>,
    /// "bring_to_front", "send_to_back", "bring_forward", "send_backward", or "move_to_index".
    pub operation: String,
    pub target_index: Option<usize>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExportPageImageReq {
    pub target: String,
    pub page_index: usize,
    pub output_path: String,
    /// "png", "jpg", "webp", "bmp", "tiff", "ico", "tga" (inferred from output_path extension if omitted).
    pub format: Option<String>,
    pub dpi: Option<u32>,
}

#[tool_router]
impl PedeEfMcpServer {
    #[tool(description = "Open and memory-map a PDF into a persistent session for fast multi-step editing (gigabyte-safe)")]
    pub async fn pdf_open(&self, Parameters(req): Parameters<OpenPdfReq>) -> Result<String, String> {
        let sid = req.session_id.unwrap_or_else(|| req.path.clone());
        let mut handle = PdfDocumentHandle::open_mmap(Path::new(&req.path)).map_err(|e| e.to_string())?;
        let summary = handle.summary().map_err(|e| e.to_string())?;
        self.sessions.write().await.insert(sid.clone(), handle);
        ok_json(&serde_json::json!({ "session_id": sid, "summary": summary }))
    }

    #[tool(description = "Close an open PDF session and release its memory mapping")]
    pub async fn pdf_close(&self, Parameters(req): Parameters<TargetReq>) -> Result<String, String> {
        let removed = self.sessions.write().await.remove(&req.target).is_some();
        ok_json(&serde_json::json!({ "closed": removed, "target": req.target }))
    }

    #[tool(description = "Inspect PDF file size, page count, page boxes/rotations, xref type, and metadata")]
    pub async fn pdf_inspect(&self, Parameters(req): Parameters<TargetReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let summary = h.summary().map_err(|e| e.to_string())?;
            let metadata = read_metadata(h.ensure_loaded_doc().map_err(|e| e.to_string())?);
            let pages = h.pages.clone();
            ok_json(&serde_json::json!({ "summary": summary, "metadata": metadata, "pages": pages }))
        })
        .await
    }

    #[tool(description = "Combine multiple PDFs in arbitrary file and page order into an output PDF")]
    pub async fn pdf_merge(&self, Parameters(req): Parameters<MergeReq>) -> Result<String, String> {
        let inputs: Vec<MergeInput<'_>> = req
            .sources
            .into_iter()
            .map(|s| {
                MergeInput::Path(MergeSourceSpec {
                    path: PathBuf::from(s.path),
                    pages: s.pages,
                })
            })
            .collect();
        let mut merged = merge_pdfs(&inputs).map_err(|e| e.to_string())?;
        let page_count = merged.get_pages().len();
        let bytes = save_document_to_bytes(&mut merged).map_err(|e| e.to_string())?;
        atomic_write(Path::new(&req.output_path), &bytes).map_err(|e| e.to_string())?;
        ok_json(&serde_json::json!({ "output_path": req.output_path, "page_count": page_count }))
    }

    #[tool(description = "Reorder, duplicate, or subset pages by 0-based indices")]
    pub async fn pdf_reorder_pages(&self, Parameters(req): Parameters<ReorderPagesReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            reorder_pages(doc, &req.new_order).map_err(|e| e.to_string())?;
            h.refresh_pages();
            ok_json(&serde_json::json!({ "page_count": h.pages.len() }))
        })
        .await
    }

    #[tool(description = "Delete specific 0-based page indices from a PDF")]
    pub async fn pdf_delete_pages(&self, Parameters(req): Parameters<DeletePagesReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            delete_pages(doc, &req.pages).map_err(|e| e.to_string())?;
            h.refresh_pages();
            ok_json(&serde_json::json!({ "page_count": h.pages.len() }))
        })
        .await
    }

    #[tool(description = "Extract specific 0-based pages into a standalone PDF")]
    pub async fn pdf_extract_pages(&self, Parameters(req): Parameters<ExtractPagesReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let mut extracted = extract_pages(doc, &req.pages).map_err(|e| e.to_string())?;
            let count = extracted.get_pages().len();
            let bytes = save_document_to_bytes(&mut extracted).map_err(|e| e.to_string())?;
            atomic_write(Path::new(&req.output_path), &bytes).map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "output_path": req.output_path, "page_count": count }))
        })
        .await
    }

    #[tool(description = "Rotate selected pages by delta degrees (90, 180, 270, -90)")]
    pub async fn pdf_rotate_pages(&self, Parameters(req): Parameters<RotatePagesReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            rotate_pages(doc, &req.pages, req.delta_degrees).map_err(|e| e.to_string())?;
            h.refresh_pages();
            ok_json(&serde_json::json!({ "rotated": req.pages }))
        })
        .await
    }

    #[tool(description = "Set selected pages to Portrait or Landscape orientation")]
    pub async fn pdf_set_orientation(&self, Parameters(req): Parameters<SetOrientationReq>) -> Result<String, String> {
        let orient = match req.orientation.to_ascii_lowercase().as_str() {
            "landscape" => Orientation::Landscape,
            _ => Orientation::Portrait,
        };
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            set_orientation(doc, &req.pages, orient).map_err(|e| e.to_string())?;
            h.refresh_pages();
            ok_json(&serde_json::json!({ "orientation": req.orientation, "pages": req.pages }))
        })
        .await
    }

    #[tool(description = "Change paper size (A4/A3/A5/Letter/Legal/Tabloid/Custom) for selected pages")]
    pub async fn pdf_resize_pages(&self, Parameters(req): Parameters<ResizePagesReq>) -> Result<String, String> {
        let paper = parse_paper(&req.paper_size, req.width_pt, req.height_pt)?;
        let mode = parse_resize_mode(req.mode.as_deref());
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            resize_pages(doc, &req.pages, paper, mode).map_err(|e| e.to_string())?;
            h.refresh_pages();
            ok_json(&serde_json::json!({ "resized": req.pages, "paper_size": req.paper_size }))
        })
        .await
    }

    #[tool(description = "List all images on a PDF page with dimensions, original format, and bounding boxes")]
    pub async fn pdf_list_images(&self, Parameters(req): Parameters<PageTargetReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let imgs = list_page_images(doc, req.page_index).map_err(|e| e.to_string())?;
            ok_json(&imgs)
        })
        .await
    }

    #[tool(description = "Extract an image object in its original format (lossless JPEG/JP2/PNG)")]
    pub async fn pdf_extract_image(&self, Parameters(req): Parameters<ExtractImageReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let extracted = extract_image_original(doc, req.object_id).map_err(|e| e.to_string())?;
            if let Some(out) = &req.output_path {
                atomic_write(Path::new(out), &extracted.bytes).map_err(|e| e.to_string())?;
                ok_json(&serde_json::json!({
                    "output_path": out,
                    "extension": extracted.extension,
                    "mime": extracted.mime,
                    "width": extracted.width,
                    "height": extracted.height,
                    "bytes": extracted.bytes.len()
                }))
            } else {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&extracted.bytes);
                ok_json(&serde_json::json!({
                    "extension": extracted.extension,
                    "mime": extracted.mime,
                    "width": extracted.width,
                    "height": extracted.height,
                    "base64": b64
                }))
            }
        })
        .await
    }

    #[tool(description = "Add an image onto a PDF page with position, size, and rotation")]
    pub async fn pdf_add_image(&self, Parameters(req): Parameters<AddImageReq>) -> Result<String, String> {
        let bytes = std::fs::read(&req.image_path).map_err(|e| e.to_string())?;
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let name = add_image_to_page(
                doc,
                req.page_index,
                &bytes,
                ImagePlacement {
                    x_pt: req.x_pt,
                    y_pt: req.y_pt,
                    width_pt: req.width_pt,
                    height_pt: req.height_pt,
                    rotation_deg: req.rotation_deg.unwrap_or(0.0),
                },
            )
            .map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "xobject_name": name }))
        })
        .await
    }

    #[tool(description = "Remove an image from a PDF page by its XObject name")]
    pub async fn pdf_remove_image(&self, Parameters(req): Parameters<RemoveImageReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let removed = remove_image_from_page(doc, req.page_index, &req.xobject_name)
                .map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "removed": removed }))
        })
        .await
    }

    #[tool(description = "Insert image files directly as manipulable PDF pages")]
    pub async fn pdf_images_to_pages(&self, Parameters(req): Parameters<ImagesToPagesReq>) -> Result<String, String> {
        let mut blobs = Vec::with_capacity(req.image_paths.len());
        for p in &req.image_paths {
            blobs.push(std::fs::read(p).map_err(|e| e.to_string())?);
        }
        let fit = match req.fit_paper.as_deref() {
            Some(name) => Some(parse_paper(name, None, None)?),
            None => None,
        };
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let created = insert_images_as_pages(doc, &blobs, req.insert_at, fit)
                .map_err(|e| e.to_string())?;
            h.refresh_pages();
            ok_json(&serde_json::json!({ "created_page_indices": created }))
        })
        .await
    }

    #[tool(description = "List all selectable vector path objects on a PDF page")]
    pub async fn pdf_list_vectors(&self, Parameters(req): Parameters<PageTargetReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let vecs = list_page_vectors(doc, req.page_index).map_err(|e| e.to_string())?;
            ok_json(&vecs)
        })
        .await
    }

    #[tool(description = "Extract a vector object from a PDF page directly as clean SVG")]
    pub async fn pdf_extract_vector_svg(&self, Parameters(req): Parameters<ExtractVectorSvgReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let svg = export_page_vector_by_index_to_svg(doc, req.page_index, req.vector_index)
                .map_err(|e| e.to_string())?;
            if let Some(out) = &req.output_path {
                atomic_write(Path::new(out), svg.as_bytes()).map_err(|e| e.to_string())?;
            }
            ok_json(&serde_json::json!({ "svg": svg, "output_path": req.output_path }))
        })
        .await
    }

    #[tool(description = "Inspect all fonts used in a PDF document or specific page")]
    pub async fn pdf_inspect_fonts(&self, Parameters(req): Parameters<FontInspectReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let fonts = inspect_fonts(doc, req.page_index).map_err(|e| e.to_string())?;
            ok_json(&fonts)
        })
        .await
    }

    #[tool(description = "Generate a complete Font Set & Font Searcher Handoff Pack (embedded binaries + SVG/PNG specimen templates + HTML/JSON)")]
    pub async fn pdf_generate_font_set(&self, Parameters(req): Parameters<GenerateFontSetReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let report = generate_font_set_package(doc, Path::new(&req.output_dir), req.page_index)
                .map_err(|e| e.to_string())?;
            ok_json(&report)
        })
        .await
    }

    #[tool(description = "Extract an embedded PDF font binary (.ttf/.otf) when available, returning file path or base64 along with language coverage")]
    pub async fn pdf_extract_font(&self, Parameters(req): Parameters<ExtractFontReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let fonts = inspect_fonts(doc, req.page_index).map_err(|e| e.to_string())?;
            let needle = req.font_name.to_ascii_lowercase();
            let font = fonts
                .iter()
                .find(|f| {
                    f.base_font.to_ascii_lowercase() == needle
                        || f.clean_name.to_ascii_lowercase() == needle
                        || f.resource_name.to_ascii_lowercase() == needle
                        || f.base_font.to_ascii_lowercase().contains(&needle)
                        || f.clean_name.to_ascii_lowercase().contains(&needle)
                })
                .ok_or_else(|| format!("Font '{}' not found in document", req.font_name))?;

            let (bytes, ext) = extract_font_binary(doc, font).map_err(|e| e.to_string())?;
            if let Some(out) = &req.output_path {
                atomic_write(Path::new(out), &bytes).map_err(|e| e.to_string())?;
                ok_json(&serde_json::json!({
                    "base_font": font.base_font,
                    "extension": ext,
                    "bytes": bytes.len(),
                    "output_path": out,
                    "complete_languages": font.complete_languages,
                }))
            } else {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                ok_json(&serde_json::json!({
                    "base_font": font.base_font,
                    "extension": ext,
                    "bytes": bytes.len(),
                    "complete_languages": font.complete_languages,
                    "base64": b64,
                }))
            }
        })
        .await
    }

    #[tool(description = "List text runs on a PDF page with coordinates, font, and size")]
    pub async fn pdf_list_text(&self, Parameters(req): Parameters<PageTargetReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let runs = list_page_text_runs(doc, req.page_index).map_err(|e| e.to_string())?;
            ok_json(&runs)
        })
        .await
    }

    #[tool(description = "Edit an existing text run on a PDF page")]
    pub async fn pdf_edit_text(&self, Parameters(req): Parameters<EditTextReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            edit_text_run(doc, req.page_index, req.run_index, &req.new_text)
                .map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "edited": true, "run_index": req.run_index }))
        })
        .await
    }

    #[tool(description = "Add a wrapped, styled text box onto a PDF page")]
    pub async fn pdf_add_text_box(&self, Parameters(req): Parameters<AddTextBoxReq>) -> Result<String, String> {
        let align = match req.align.as_deref().unwrap_or("left").to_ascii_lowercase().as_str() {
            "center" => TextAlign::Center,
            "right" => TextAlign::Right,
            _ => TextAlign::Left,
        };
        let spec = TextBoxSpec {
            x_pt: req.x_pt,
            y_pt: req.y_pt,
            width_pt: req.width_pt,
            height_pt: req.height_pt,
            text: req.text,
            font_name: req.font_name.unwrap_or_else(|| "Helvetica".into()),
            font_size: req.font_size.unwrap_or(12.0),
            color_rgb: req.color_rgb.unwrap_or([0, 0, 0]),
            bg_color_rgb: None,
            border_color_rgb: None,
            rotation_deg: req.rotation_deg.unwrap_or(0.0),
            align,
        };
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            add_text_box(doc, req.page_index, &spec).map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "added": true }))
        })
        .await
    }

    #[tool(description = "List all embedded hyperlinks on a PDF page")]
    pub async fn pdf_list_links(&self, Parameters(req): Parameters<PageTargetReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let links = list_page_links(doc, req.page_index).map_err(|e| e.to_string())?;
            ok_json(&links)
        })
        .await
    }

    #[tool(description = "Add an embedded URI or internal page hyperlink onto a PDF page")]
    pub async fn pdf_add_link(&self, Parameters(req): Parameters<AddLinkReq>) -> Result<String, String> {
        let target_link = if let Some(u) = req.uri {
            LinkTarget::Uri(u)
        } else if let Some(p) = req.goto_page {
            LinkTarget::GoToPage(p)
        } else {
            return Err("provide either uri or goto_page".into());
        };
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let oid = add_link(doc, req.page_index, req.rect, target_link).map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "object_id": oid }))
        })
        .await
    }

    #[tool(description = "Update an existing hyperlink's rectangle or destination")]
    pub async fn pdf_edit_link(&self, Parameters(req): Parameters<EditLinkReq>) -> Result<String, String> {
        let new_target = if let Some(u) = req.new_uri {
            Some(LinkTarget::Uri(u))
        } else {
            req.new_goto_page.map(LinkTarget::GoToPage)
        };
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            update_link(doc, req.page_index, req.link_object_id, req.new_rect, new_target)
                .map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "updated": true }))
        })
        .await
    }

    #[tool(description = "Remove an embedded hyperlink from a PDF page")]
    pub async fn pdf_remove_link(&self, Parameters(req): Parameters<RemoveLinkReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let removed = remove_link(doc, req.page_index, req.link_object_id)
                .map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "removed": removed }))
        })
        .await
    }

    #[tool(description = "Add a visual signature (typed or image stamp + AcroForm signature field) onto a PDF page")]
    pub async fn pdf_add_signature(&self, Parameters(req): Parameters<AddSignatureReq>) -> Result<String, String> {
        let appearance = if let Some(img_path) = &req.image_path {
            SignatureAppearance::ImageBytes(std::fs::read(img_path).map_err(|e| e.to_string())?)
        } else {
            SignatureAppearance::TypedText {
                text: req.typed_text.unwrap_or_else(|| req.signer_name.clone()),
                color_rgb: [15, 35, 115],
            }
        };
        let opts = SignatureOptions {
            signer_name: req.signer_name,
            reason: req.reason,
            location: None,
            include_timestamp_caption: true,
            add_acroform_sig_field: true,
        };
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let fid = add_signature(doc, req.page_index, req.rect, &appearance, &opts)
                .map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "signature_field_id": fid }))
        })
        .await
    }

    #[tool(description = "Read PDF document Info metadata")]
    pub async fn pdf_get_metadata(&self, Parameters(req): Parameters<TargetReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            ok_json(&read_metadata(doc))
        })
        .await
    }

    #[tool(description = "Update PDF document Info and XMP metadata")]
    pub async fn pdf_set_metadata(&self, Parameters(req): Parameters<SetMetadataReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let mut meta = read_metadata(doc);
            if req.title.is_some() { meta.title = req.title; }
            if req.author.is_some() { meta.author = req.author; }
            if req.subject.is_some() { meta.subject = req.subject; }
            if req.keywords.is_some() { meta.keywords = req.keywords; }
            if req.creator.is_some() { meta.creator = req.creator; }
            if req.producer.is_some() { meta.producer = req.producer; }
            if let Some(c) = req.custom {
                meta.custom.extend(c);
            }
            write_metadata(doc, &meta).map_err(|e| e.to_string())?;
            ok_json(&meta)
        })
        .await
    }

    #[tool(description = "Export PDF preserving original context (incremental) or clean repack")]
    pub async fn pdf_export(&self, Parameters(req): Parameters<ExportReq>) -> Result<String, String> {
        let mode = match req.mode.as_deref().unwrap_or("incremental") {
            "clean_repack" | "repack" => ExportMode::CleanRepack,
            _ => ExportMode::OriginalContextIncremental,
        };
        self.with_doc_mut(&req.target, |h| {
            let stats = export_document(h, Path::new(&req.output_path), mode)
                .map_err(|e| e.to_string())?;
            ok_json(&stats)
        })
        .await
    }

    #[tool(description = "Save a non-destructive .pedeef safe work project")]
    pub async fn pdf_project_save(&self, Parameters(req): Parameters<SaveProjectReq>) -> Result<String, String> {
        self.with_doc_mut(&req.target, |h| {
            let src_path = h.path().map(|p| p.to_path_buf());
            let mut proj = SafeProject::create_new(Path::new(&req.project_dir), src_path.as_deref())
                .map_err(|e| e.to_string())?;
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let bytes = save_document_to_bytes(doc).map_err(|e| e.to_string())?;
            proj.save_working_snapshot(&bytes).map_err(|e| e.to_string())?;
            ok_json(&proj.manifest)
        })
        .await
    }

    #[tool(description = "Load a .pedeef safe work project into an active session")]
    pub async fn pdf_project_load(&self, Parameters(req): Parameters<LoadProjectReq>) -> Result<String, String> {
        let proj = SafeProject::open(Path::new(&req.project_dir)).map_err(|e| e.to_string())?;
        let mut handle = if let Some(bytes) = proj.load_working_snapshot().map_err(|e| e.to_string())? {
            PdfDocumentHandle::from_bytes(bytes, proj.source_pdf_path().ok())
                .map_err(|e| e.to_string())?
        } else {
            let src = proj.source_pdf_path().map_err(|e| e.to_string())?;
            PdfDocumentHandle::open_mmap(&src).map_err(|e| e.to_string())?
        };
        let summary = handle.summary().map_err(|e| e.to_string())?;
        let sid = req.session_id.unwrap_or_else(|| req.project_dir.clone());
        self.sessions.write().await.insert(sid.clone(), handle);
        ok_json(&serde_json::json!({ "session_id": sid, "summary": summary, "manifest": proj.manifest }))
    }

    #[tool(description = "Run OCR on a PDF page, arrange recognized words into clean text blocks using matched fonts, and optionally embed them as editable text objects")]
    pub async fn pdf_ocr_page(&self, Parameters(req): Parameters<OcrPageReq>) -> Result<String, String> {
        let bytes = self
            .with_doc_mut(&req.target, |h| {
                let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
                save_document_to_bytes(doc).map_err(|e| e.to_string())
            })
            .await?;

        let existing_fonts = PdfDocumentHandle::from_bytes(bytes.clone(), None)
            .ok()
            .and_then(|mut h| {
                let doc = h.ensure_loaded_doc().ok()?;
                let list = inspect_fonts(doc, Some(req.page_index)).ok()?;
                Some(list.into_iter().map(|f| f.clean_name).collect::<Vec<_>>())
            })
            .unwrap_or_default();

        let renderer = HybridRenderer::new();
        let opts = OcrOptions {
            language: req.language,
            dpi: req.dpi.unwrap_or(240),
            replace_background: req.replace_background.unwrap_or(true),
            crop_rect_pt: req.crop_rect_pt,
        };
        let (new_bytes, report) = renderer
            .ocr_scan_and_apply(&bytes, req.page_index, &opts, &existing_fonts)
            .map_err(|e| e.to_string())?;

        if req.apply_to_pdf.unwrap_or(true) && !report.blocks.is_empty() {
            if let Some(out) = &req.output_path {
                atomic_write(Path::new(out), &new_bytes).map_err(|e| e.to_string())?;
            }
            let mut sessions = self.sessions.write().await;
            if sessions.contains_key(&req.target) {
                let orig = sessions.get(&req.target).and_then(|h| h.path().map(|p| p.to_path_buf()));
                if let Ok(mut updated) = PdfDocumentHandle::from_bytes(new_bytes, orig) {
                    let _ = updated.ensure_loaded_doc();
                    updated.refresh_pages();
                    sessions.insert(req.target.clone(), updated);
                }
            }
        }
        ok_json(&report)
    }

    #[tool(description = "Apply a customizable text or image watermark (scale, angle, opacity, single anchor or staggered/grid tiling, foreground or behind content)")]
    pub async fn pdf_add_watermark(&self, Parameters(req): Parameters<AddWatermarkReq>) -> Result<String, String> {
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let total = pede_ef_core::ops::page_ids(doc).len();
            let pages: Vec<usize> = match &req.pages {
                Some(p) if !p.is_empty() => p.iter().copied().filter(|&i| i < total).collect(),
                _ => (0..total).collect(),
            };
            let source = if let Some(img_path) = &req.image_path {
                let bytes = std::fs::read(img_path).map_err(|e| e.to_string())?;
                WatermarkSource::Image {
                    image_bytes: bytes,
                    base_width_pt: req.image_width_pt.unwrap_or(180.0),
                }
            } else {
                WatermarkSource::Text {
                    text: req.text.unwrap_or_else(|| "CONFIDENTIAL".into()),
                    font_name: req.font_name.unwrap_or_else(|| "Helvetica-Bold".into()),
                    font_size_pt: req.font_size_pt.unwrap_or(44.0),
                    color_rgb: req.color_rgb.unwrap_or([120, 128, 145]),
                }
            };
            let tiling = match req.tiling_mode.as_deref().unwrap_or("grid").to_ascii_lowercase().as_str() {
                "single" => {
                    let anchor = match req.anchor.as_deref().unwrap_or("center").to_ascii_lowercase().as_str() {
                        "top_left" | "tl" => WatermarkAnchor::TopLeft,
                        "top_right" | "tr" => WatermarkAnchor::TopRight,
                        "bottom_left" | "bl" => WatermarkAnchor::BottomLeft,
                        "bottom_right" | "br" => WatermarkAnchor::BottomRight,
                        _ => WatermarkAnchor::Center,
                    };
                    WatermarkTiling::Single {
                        anchor,
                        offset_x_pt: req.offset_x_pt.unwrap_or(0.0),
                        offset_y_pt: req.offset_y_pt.unwrap_or(0.0),
                    }
                }
                _ => WatermarkTiling::Grid {
                    gap_x_pt: req.gap_x_pt.unwrap_or(220.0),
                    gap_y_pt: req.gap_y_pt.unwrap_or(180.0),
                    stagger_rows: req.stagger_rows.unwrap_or(true),
                    margin_pt: req.margin_pt.unwrap_or(36.0),
                },
            };
            let spec = WatermarkSpec {
                source,
                scale: req.scale.unwrap_or(1.0),
                angle_deg: req.angle_deg.unwrap_or(35.0),
                opacity: req.opacity.unwrap_or(0.25),
                tiling,
                behind_content: req.behind_content.unwrap_or(false),
            };
            let count = apply_watermark(doc, &pages, &spec).map_err(|e| e.to_string())?;
            h.refresh_pages();
            ok_json(&serde_json::json!({ "watermarked_pages": count }))
        })
        .await
    }

    #[tool(description = "Reorder visual object Z-order layers on a PDF page (bring_to_front, send_to_back, bring_forward, send_backward, move_to_index)")]
    pub async fn pdf_reorder_layers(&self, Parameters(req): Parameters<ReorderLayersReq>) -> Result<String, String> {
        let bytes = self
            .with_doc_mut(&req.target, |h| {
                let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
                save_document_to_bytes(doc).map_err(|e| e.to_string())
            })
            .await?;
        let op = match req.operation.to_ascii_lowercase().as_str() {
            "bring_to_front" | "front" => LayerOrderOp::BringToFront,
            "send_to_back" | "back" => LayerOrderOp::SendToBack,
            "bring_forward" | "forward" => LayerOrderOp::BringForward,
            "send_backward" | "backward" => LayerOrderOp::SendBackward,
            "move_to_index" => LayerOrderOp::MoveToIndex(req.target_index.unwrap_or(0)),
            other => return Err(format!("Unknown layer operation '{other}'")),
        };
        let renderer = HybridRenderer::new();
        let (new_bytes, updated_indices) = renderer
            .apply_layer_order(&bytes, req.page_index, &req.object_indices, op)
            .map_err(|e| e.to_string())?;
        if let Some(out) = &req.output_path {
            atomic_write(Path::new(out), &new_bytes).map_err(|e| e.to_string())?;
        }
        let mut sessions = self.sessions.write().await;
        if sessions.contains_key(&req.target) {
            let orig = sessions.get(&req.target).and_then(|h| h.path().map(|p| p.to_path_buf()));
            if let Ok(mut updated) = PdfDocumentHandle::from_bytes(new_bytes, orig) {
                let _ = updated.ensure_loaded_doc();
                updated.refresh_pages();
                sessions.insert(req.target.clone(), updated);
            }
        }
        ok_json(&serde_json::json!({ "updated_layer_indices": updated_indices }))
    }

    #[tool(description = "Export any PDF page as an image file (png, jpg, webp, bmp, tiff, ico, tga) at custom DPI")]
    pub async fn pdf_export_page_image(&self, Parameters(req): Parameters<ExportPageImageReq>) -> Result<String, String> {
        let fmt = if let Some(f) = &req.format {
            PageImageFormat::from_extension(f)
                .ok_or_else(|| format!("Unsupported image format '{f}'"))?
        } else {
            let ext = Path::new(&req.output_path)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png");
            PageImageFormat::from_extension(ext).unwrap_or(PageImageFormat::Png)
        };
        let dpi = req.dpi.unwrap_or(300);
        let bytes = self
            .with_doc_mut(&req.target, |h| {
                let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
                save_document_to_bytes(doc).map_err(|e| e.to_string())
            })
            .await?;
        let renderer = HybridRenderer::new();
        let written = renderer
            .export_page_as_image_file(&bytes, req.page_index, dpi, fmt, Path::new(&req.output_path))
            .map_err(|e| e.to_string())?;
        ok_json(&serde_json::json!({
            "output_path": req.output_path,
            "format": fmt.extension(),
            "dpi": dpi,
            "bytes_written": written
        }))
    }
}

#[tool_handler(
    name = "pede-ef",
    version = "0.2.0",
    instructions = "pede-ef high-performance Rust PDF manipulator MCP server. Use pdf_open for gigabyte-scale multi-step edits, or pass file paths directly."
)]
impl ServerHandler for PedeEfMcpServer {}

pub async fn run_stdio() -> anyhow::Result<()> {
    let server = PedeEfMcpServer::new();
    let running = rmcp::serve_server(server, rmcp::transport::stdio()).await?;
    running.waiting().await?;
    Ok(())
}
