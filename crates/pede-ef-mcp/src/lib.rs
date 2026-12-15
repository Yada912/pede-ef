use base64::Engine as _;
use pede_ef_core::ops::codes::{scan_codes_in_bytes, scan_codes_in_rgba};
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
use pede_ef_core::ops::svg::{add_svg_to_page, SvgPlacement};
use pede_ef_core::ops::text::{add_text_box, edit_text_run, list_page_text_runs, TextAlign, TextBoxSpec};
use pede_ef_core::ops::vectors::{export_page_vector_by_index_to_svg, list_page_vectors};
use pede_ef_core::ops::watermark::{apply_watermark, WatermarkAnchor, WatermarkSource, WatermarkSpec, WatermarkTiling};
use pede_ef_core::{atomic_write, PdfDocumentHandle, SafeProject};
use pede_ef_render::{
    AlignEdge, HybridRenderer, ImageExtractMode, LayerOrderOp, ObjectStyleUpdate, ObjectTransform,
    OcrOptions, PageImageFormat, ShapeKind, ShapeSpec, VisualObjectKind,
};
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

    async fn export_bytes_for_target(&self, target: &str) -> Result<Vec<u8>, String> {
        self.with_doc_mut(target, |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            save_document_to_bytes(doc).map_err(|e| e.to_string())
        })
        .await
    }

    async fn commit_bytes_to_session(
        &self,
        target: &str,
        output_path: Option<&str>,
        new_bytes: Vec<u8>,
    ) -> Result<(), String> {
        if let Some(out) = output_path {
            atomic_write(Path::new(out), &new_bytes).map_err(|e| e.to_string())?;
        }
        let mut sessions = self.sessions.write().await;
        if sessions.contains_key(target) {
            let orig = sessions.get(target).and_then(|h| h.path().map(|p| p.to_path_buf()));
            if let Ok(mut updated) = PdfDocumentHandle::from_bytes(new_bytes, orig) {
                let _ = updated.ensure_loaded_doc();
                updated.refresh_pages();
                sessions.insert(target.to_string(), updated);
            }
        }
        Ok(())
    }
}

fn ok_json<T: Serialize>(v: &T) -> Result<String, String> {
    // Compact single-line JSON saves ~25-35% tokens in LLM tool responses vs pretty-printing.
    serde_json::to_string(v).map_err(|e| e.to_string())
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
    /// Mimic scanned width/opacity so replaced text closely matches scan proportions (default false).
    pub mimic_scan_appearance: Option<bool>,
    /// Generate a vector .ttf glyph font from scanned character bitmaps (default false).
    pub generate_vector_font: Option<bool>,
    /// Optional file path to save the synthesized OCR `.ttf` font.
    pub font_ttf_output_path: Option<String>,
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

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GuideReq {
    /// Optional category filter ("session", "pages", "objects", "search", "ocr", "fonts", "codes", "batch").
    pub category: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct InspectVisualReq {
    pub target: String,
    pub page_index: usize,
    /// Optional filter: "text", "image", "path", or "form".
    pub kind: Option<String>,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FindReq {
    pub target: String,
    /// "text", "image", "vector", or "all" (default: "all").
    pub target_kind: Option<String>,
    /// "content", "font", "size", "color", or "object_name" (default: "content").
    pub match_mode: Option<String>,
    pub query: Option<String>,
    pub case_sensitive: Option<bool>,
    pub font_filter: Option<String>,
    pub size_min: Option<f32>,
    pub size_max: Option<f32>,
    pub color_rgb: Option<[u8; 3]>,
    pub image_signature: Option<u64>,
    /// Optional 0-based page indices; omit to search all pages.
    pub pages: Option<Vec<usize>>,
    /// Max matches returned to keep responses token-compact (default: 100).
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReplaceReq {
    pub target: String,
    /// "text", "image", "vector", or "all".
    pub target_kind: String,
    /// "content", "font", "size", "color", or "object_name".
    pub match_mode: Option<String>,
    pub query: Option<String>,
    pub case_sensitive: Option<bool>,
    pub font_filter: Option<String>,
    pub size_min: Option<f32>,
    pub size_max: Option<f32>,
    pub color_filter: Option<[u8; 3]>,
    pub image_signature: Option<u64>,
    pub pages: Option<Vec<usize>>,
    pub new_text: Option<String>,
    pub new_font_name: Option<String>,
    pub new_color_rgb: Option<[u8; 3]>,
    pub replacement_image_path: Option<String>,
    pub delete_matches: Option<bool>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddShapeReq {
    pub target: String,
    pub page_index: usize,
    /// "rect", "rounded_rect", "ellipse", "triangle", "diamond", "pentagon", "hexagon", "star", "line", "arrow", "double_arrow".
    pub shape_kind: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub fill_rgba: Option<[u8; 4]>,
    pub stroke_rgba: Option<[u8; 4]>,
    pub stroke_width_pt: Option<f32>,
    pub corner_radius_pt: Option<f32>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddSvgReq {
    pub target: String,
    pub page_index: usize,
    /// Path to a `.svg` file on disk (provide either `svg_path` or `svg_markup`).
    pub svg_path: Option<String>,
    /// Inline SVG XML string.
    pub svg_markup: Option<String>,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: Option<f64>,
    pub height_pt: Option<f64>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ChangeTextFontReq {
    pub target: String,
    pub page_index: usize,
    pub object_indices: Vec<usize>,
    pub font_name: String,
    /// Optional `.ttf`/`.otf` path to embed custom TrueType glyphs.
    pub ttf_path: Option<String>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TransformObjectsReq {
    pub target: String,
    pub page_index: usize,
    pub object_indices: Vec<usize>,
    /// "translate", "scale", "rotate", "flip_h", "flip_v", "align", "set_bounds", or "delete".
    pub operation: String,
    pub dx_pt: Option<f64>,
    pub dy_pt: Option<f64>,
    pub sx: Option<f64>,
    pub sy: Option<f64>,
    pub angle_deg: Option<f32>,
    /// Align edge when operation == "align": "left", "right", "top", "bottom", "center_h", "center_v".
    pub align_edge: Option<String>,
    /// [x_pt, y_pt, width_pt, height_pt] when operation == "set_bounds".
    pub bounds_pt: Option<[f64; 4]>,
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExtractVisualImageReq {
    pub target: String,
    pub page_index: usize,
    pub object_index: usize,
    /// "raw", "transparent_png", or "white_bg_png" (default: "raw").
    pub mode: Option<String>,
    /// Prefer writing directly to a file to save tokens instead of returning base64.
    pub output_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScanCodesReq {
    pub target: String,
    pub page_index: usize,
    /// Optional visual image object index to scan directly; omit to scan `crop_rect_pt` or full page.
    pub object_index: Option<usize>,
    /// Optional [x_pt, y_pt, width_pt, height_pt] region to scan at high DPI.
    pub crop_rect_pt: Option<[f64; 4]>,
    pub dpi: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MeasureReq {
    pub target: Option<String>,
    pub page_index: Option<usize>,
    /// Start point [x_pt, y_pt] in PDF points.
    pub p1_pt: Option<[f64; 2]>,
    /// End point [x_pt, y_pt] in PDF points.
    pub p2_pt: Option<[f64; 2]>,
    /// Optional pair of visual object indices whose center-to-center distance will be measured.
    pub object_index_a: Option<usize>,
    pub object_index_b: Option<usize>,
    /// "mm" (default), "cm", "in", "pt", or "px".
    pub unit: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BatchOp {
    RotatePages {
        pages: Vec<usize>,
        delta_degrees: i32,
    },
    SetOrientation {
        pages: Vec<usize>,
        orientation: String,
    },
    ResizePages {
        pages: Vec<usize>,
        paper_size: String,
        width_pt: Option<f64>,
        height_pt: Option<f64>,
        mode: Option<String>,
    },
    DeletePages {
        pages: Vec<usize>,
    },
    SetMetadata {
        title: Option<String>,
        author: Option<String>,
        subject: Option<String>,
        keywords: Option<String>,
    },
    AddTextBox {
        page_index: usize,
        x_pt: f64,
        y_pt: f64,
        width_pt: f64,
        height_pt: f64,
        text: String,
        font_name: Option<String>,
        font_size: Option<f64>,
        color_rgb: Option<[u8; 3]>,
    },
    AddWatermarkText {
        pages: Option<Vec<usize>>,
        text: String,
        font_size_pt: Option<f64>,
        angle_deg: Option<f64>,
        opacity: Option<f64>,
    },
    AddLink {
        page_index: usize,
        rect: [f64; 4],
        uri: Option<String>,
        goto_page: Option<usize>,
    },
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BatchReq {
    pub target: String,
    pub ops: Vec<BatchOp>,
    pub output_path: Option<String>,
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

    #[tool(description = "Run OCR on a PDF page, arrange recognized words into clean text blocks, optionally mimic scan appearance or synthesize a .ttf glyph font")]
    pub async fn pdf_ocr_page(&self, Parameters(req): Parameters<OcrPageReq>) -> Result<String, String> {
        let bytes = self.export_bytes_for_target(&req.target).await?;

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
            mimic_scan_appearance: req.mimic_scan_appearance.unwrap_or(false),
            generate_vector_font: req.generate_vector_font.unwrap_or(false),
            ..Default::default()
        };
        let (new_bytes, report) = renderer
            .ocr_scan_and_apply(&bytes, req.page_index, &opts, &existing_fonts)
            .map_err(|e| e.to_string())?;

        if let (Some(ttf_out), Some(ttf_bytes)) =
            (&req.font_ttf_output_path, &report.generated_font_ttf)
        {
            atomic_write(Path::new(ttf_out), ttf_bytes).map_err(|e| e.to_string())?;
        }
        if req.apply_to_pdf.unwrap_or(true) && !report.blocks.is_empty() {
            self.commit_bytes_to_session(&req.target, req.output_path.as_deref(), new_bytes)
                .await?;
        }
        // Omit large raw font byte array from JSON reply to keep token usage minimal
        ok_json(&serde_json::json!({
            "page_index": report.page_index,
            "block_count": report.blocks.len(),
            "language_used": report.language_used,
            "full_text": report.full_text,
            "suggested_fonts": report.suggested_fonts,
            "generated_font_chars": report.generated_font_chars,
            "font_ttf_saved_to": req.font_ttf_output_path,
            "blocks": report.blocks,
        }))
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
        let bytes = self.export_bytes_for_target(&req.target).await?;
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
        self.commit_bytes_to_session(&req.target, req.output_path.as_deref(), new_bytes)
            .await?;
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
        let bytes = self.export_bytes_for_target(&req.target).await?;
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

    #[tool(description = "Return concise, token-efficient agent workflow rules, coordinate system reference, and tool catalog")]
    pub async fn pdf_guide(&self, Parameters(req): Parameters<GuideReq>) -> Result<String, String> {
        let cat_filter = req.category.as_deref().map(|s| s.to_ascii_lowercase());
        let catalog = [
            ("session", "pdf_open,pdf_close,pdf_inspect,pdf_export,pdf_project_save,pdf_project_load,pdf_batch"),
            ("pages", "pdf_merge,pdf_reorder_pages,pdf_delete_pages,pdf_extract_pages,pdf_rotate_pages,pdf_set_orientation,pdf_resize_pages,pdf_export_page_image"),
            ("search", "pdf_inspect_visual,pdf_find,pdf_replace"),
            ("objects", "pdf_list_images,pdf_extract_image,pdf_extract_image_mode,pdf_add_image,pdf_remove_image,pdf_images_to_pages,pdf_list_vectors,pdf_extract_vector_svg,pdf_add_shape,pdf_add_svg,pdf_transform_objects,pdf_reorder_layers,pdf_add_watermark"),
            ("text_fonts", "pdf_list_text,pdf_edit_text,pdf_add_text_box,pdf_change_text_font,pdf_inspect_fonts,pdf_generate_font_set,pdf_extract_font"),
            ("ocr_codes", "pdf_ocr_page,pdf_scan_codes,pdf_measure"),
            ("links_meta", "pdf_list_links,pdf_add_link,pdf_edit_link,pdf_remove_link,pdf_add_signature,pdf_get_metadata,pdf_set_metadata"),
        ];
        let tools_by_cat: BTreeMap<&str, Vec<&str>> = catalog
            .into_iter()
            .filter(|(c, _)| cat_filter.as_ref().is_none_or(|f| c.contains(f)))
            .map(|(c, list)| (c, list.split(',').collect()))
            .collect();

        ok_json(&serde_json::json!({
            "workflow": [
                "1. Call pdf_open once -> reuse returned session_id for all edits.",
                "2. Inspect selectively: pass page_index, kind, and limit instead of dumping all objects.",
                "3. Batch mutations with pdf_batch or pdf_replace -> avoids per-edit round-trips.",
                "4. Prefer output_path on image/font extract tools to avoid huge base64 strings.",
                "5. Call pdf_export once with mode='incremental' (gigabyte-fast) or 'clean_repack'."
            ],
            "coords": "Origin=(0,0) bottom-left of MediaBox in PDF points: 1pt = 25.4/72 mm = 96/72 px (72pt = 1in). Pages & object indices are 0-based.",
            "categories": tools_by_cat
        }))
    }

    #[tool(description = "Inspect PDFium visual page objects (text, image, path, form) with optional kind filter, offset, and limit")]
    pub async fn pdf_inspect_visual(&self, Parameters(req): Parameters<InspectVisualReq>) -> Result<String, String> {
        let bytes = self.export_bytes_for_target(&req.target).await?;
        let renderer = HybridRenderer::new();
        let layout = renderer
            .inspect_page_visual_objects(&bytes, req.page_index)
            .map_err(|e| e.to_string())?;
        let kind_filter = req.kind.as_deref().map(|s| s.to_ascii_lowercase());
        let mut filtered: Vec<_> = layout
            .objects
            .into_iter()
            .filter(|o| match kind_filter.as_deref() {
                Some("text") => o.kind == VisualObjectKind::Text,
                Some("image") => o.kind == VisualObjectKind::Image,
                Some("path") | Some("vector") => o.kind == VisualObjectKind::Path,
                Some("form") => o.kind == VisualObjectKind::Form,
                _ => true,
            })
            .collect();
        let total = filtered.len();
        let offset = req.offset.unwrap_or(0).min(total);
        let limit = req.limit.unwrap_or(100);
        let slice: Vec<_> = filtered.drain(offset..(offset + limit).min(total)).collect();
        ok_json(&serde_json::json!({
            "page_index": req.page_index,
            "width_pt": layout.width_pt,
            "height_pt": layout.height_pt,
            "total_matching": total,
            "offset": offset,
            "objects": slice
        }))
    }

    #[tool(description = "Search text, images, or vector objects across pages by content, font, size, color, or image signature")]
    pub async fn pdf_find(&self, Parameters(req): Parameters<FindReq>) -> Result<String, String> {
        let (bytes, page_total) = self
            .with_doc_mut(&req.target, |h| {
                let page_total = h.summary().map_err(|e| e.to_string())?.page_count;
                let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
                let bytes = save_document_to_bytes(doc).map_err(|e| e.to_string())?;
                Ok((bytes, page_total))
            })
            .await?;
        let target_pages: Vec<usize> = match req.pages {
            Some(p) if !p.is_empty() => p.into_iter().filter(|&i| i < page_total).collect(),
            _ => (0..page_total).collect(),
        };
        let renderer = HybridRenderer::new();
        let limit = req.limit.unwrap_or(100);
        let mut matches = Vec::new();
        for p in target_pages {
            let layout = renderer
                .inspect_page_visual_objects(&bytes, p)
                .unwrap_or_default();
            for o in &layout.objects {
                if mcp_object_matches(
                    o,
                    req.target_kind.as_deref().unwrap_or("all"),
                    req.match_mode.as_deref().unwrap_or("content"),
                    req.query.as_deref().unwrap_or(""),
                    req.case_sensitive.unwrap_or(false),
                    req.font_filter.as_deref().unwrap_or(""),
                    req.size_min,
                    req.size_max,
                    req.color_rgb,
                    req.image_signature,
                ) {
                    matches.push(serde_json::json!({
                        "page_index": p,
                        "object_index": o.object_index,
                        "kind": o.kind,
                        "bounds_pt": [o.x_pt, o.y_pt, o.width_pt, o.height_pt],
                        "text": o.text,
                        "font": o.font_name,
                        "size_pt": o.font_size_pt,
                        "fill_rgba": o.fill_rgba,
                        "image_signature": o.image_signature
                    }));
                    if matches.len() >= limit {
                        return ok_json(&serde_json::json!({ "truncated": true, "matches": matches }));
                    }
                }
            }
        }
        ok_json(&serde_json::json!({ "truncated": false, "count": matches.len(), "matches": matches }))
    }

    #[tool(description = "Find and replace matching text, fonts, colors, images, or vector styles across pages in one batch call")]
    pub async fn pdf_replace(&self, Parameters(req): Parameters<ReplaceReq>) -> Result<String, String> {
        let (mut bytes, page_total) = self
            .with_doc_mut(&req.target, |h| {
                let page_total = h.summary().map_err(|e| e.to_string())?.page_count;
                let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
                let bytes = save_document_to_bytes(doc).map_err(|e| e.to_string())?;
                Ok((bytes, page_total))
            })
            .await?;
        let pages: Vec<usize> = match &req.pages {
            Some(p) if !p.is_empty() => p.iter().copied().filter(|&i| i < page_total).collect(),
            _ => (0..page_total).collect(),
        };
        let repl_img_bytes = match &req.replacement_image_path {
            Some(p) => Some(std::fs::read(p).map_err(|e| e.to_string())?),
            None => None,
        };
        let renderer = HybridRenderer::new();
        let mode = req.match_mode.as_deref().unwrap_or("content");
        let query = req.query.as_deref().unwrap_or("");
        let cs = req.case_sensitive.unwrap_or(false);
        let mut modified = 0usize;

        for p in pages {
            let layout = renderer.inspect_page_visual_objects(&bytes, p).unwrap_or_default();
            let mut matched_ids = Vec::new();
            let mut matched_texts = Vec::new();
            for o in &layout.objects {
                if mcp_object_matches(
                    o,
                    &req.target_kind,
                    mode,
                    query,
                    cs,
                    req.font_filter.as_deref().unwrap_or(""),
                    req.size_min,
                    req.size_max,
                    req.color_filter,
                    req.image_signature,
                ) {
                    matched_ids.push(o.object_index);
                    if o.kind == VisualObjectKind::Text {
                        matched_texts.push((o.object_index, o.text.clone().unwrap_or_default()));
                    }
                }
            }
            if matched_ids.is_empty() {
                continue;
            }
            if req.delete_matches.unwrap_or(false) {
                bytes = renderer
                    .transform_page_objects(&bytes, p, &matched_ids, ObjectTransform::Delete)
                    .map_err(|e| e.to_string())?;
                modified += matched_ids.len();
                continue;
            }
            if let Some(new_txt) = &req.new_text {
                for (oid, orig) in matched_texts {
                    let next_s = if mode.eq_ignore_ascii_case("content") && !query.is_empty() {
                        if cs { orig.replace(query, new_txt) } else { replace_ci(&orig, query, new_txt) }
                    } else {
                        new_txt.clone()
                    };
                    if let Ok((nb, _)) = renderer.edit_text_object_in_original_font(&bytes, p, oid, &next_s) {
                        bytes = nb;
                        modified += 1;
                    }
                }
            }
            if let Some(nf) = &req.new_font_name {
                bytes = renderer
                    .change_text_objects_font(&bytes, p, &matched_ids, nf, None)
                    .map_err(|e| e.to_string())?;
                modified += matched_ids.len();
            }
            if let Some([r, g, b]) = req.new_color_rgb {
                let upd = ObjectStyleUpdate {
                    fill_rgba: Some([r, g, b, 255]),
                    fill_enabled: Some(true),
                    ..Default::default()
                };
                bytes = renderer
                    .set_objects_style(&bytes, p, &matched_ids, &upd)
                    .map_err(|e| e.to_string())?;
                modified += matched_ids.len();
            }
            if let Some(img_b) = &repl_img_bytes {
                for oid in matched_ids {
                    if let Ok(nb) = renderer.replace_image_object(&bytes, p, oid, img_b) {
                        bytes = nb;
                        modified += 1;
                    }
                }
            }
        }
        self.commit_bytes_to_session(&req.target, req.output_path.as_deref(), bytes)
            .await?;
        ok_json(&serde_json::json!({ "modified_count": modified }))
    }

    #[tool(description = "Add any of 11 vector shapes (rect, rounded_rect, ellipse, triangle, diamond, pentagon, hexagon, star, line, arrow, double_arrow)")]
    pub async fn pdf_add_shape(&self, Parameters(req): Parameters<AddShapeReq>) -> Result<String, String> {
        let kind = parse_shape_kind(&req.shape_kind)?;
        let bytes = self.export_bytes_for_target(&req.target).await?;
        let spec = ShapeSpec {
            kind,
            x_pt: req.x_pt,
            y_pt: req.y_pt,
            width_pt: req.width_pt,
            height_pt: req.height_pt,
            fill_rgba: req.fill_rgba,
            stroke_rgba: req.stroke_rgba.or(Some([15, 23, 42, 255])),
            stroke_width_pt: req.stroke_width_pt.unwrap_or(1.5),
            corner_radius_pt: req.corner_radius_pt.unwrap_or(8.0),
        };
        let renderer = HybridRenderer::new();
        let new_bytes = renderer
            .add_shape_object(&bytes, req.page_index, &spec)
            .map_err(|e| e.to_string())?;
        self.commit_bytes_to_session(&req.target, req.output_path.as_deref(), new_bytes)
            .await?;
        ok_json(&serde_json::json!({ "added_shape": req.shape_kind }))
    }

    #[tool(description = "Import an SVG file or inline SVG markup directly as crisp native PDF vector paths")]
    pub async fn pdf_add_svg(&self, Parameters(req): Parameters<AddSvgReq>) -> Result<String, String> {
        let svg_text = if let Some(p) = &req.svg_path {
            std::fs::read_to_string(p).map_err(|e| e.to_string())?
        } else if let Some(m) = req.svg_markup {
            m
        } else {
            return Err("provide svg_path or svg_markup".into());
        };
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            let (w_pt, h_pt) = add_svg_to_page(
                doc,
                req.page_index,
                &svg_text,
                SvgPlacement {
                    x_pt: req.x_pt,
                    y_pt: req.y_pt,
                    width_pt: req.width_pt,
                    height_pt: req.height_pt,
                },
            )
            .map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({ "width_pt": w_pt, "height_pt": h_pt }))
        })
        .await
    }

    #[tool(description = "Change the font of selected visual text object(s) to any standard PDF font or custom .ttf/.otf font file")]
    pub async fn pdf_change_text_font(&self, Parameters(req): Parameters<ChangeTextFontReq>) -> Result<String, String> {
        let ttf_bytes = match &req.ttf_path {
            Some(p) => Some(std::fs::read(p).map_err(|e| e.to_string())?),
            None => None,
        };
        let bytes = self.export_bytes_for_target(&req.target).await?;
        let renderer = HybridRenderer::new();
        let new_bytes = renderer
            .change_text_objects_font(
                &bytes,
                req.page_index,
                &req.object_indices,
                &req.font_name,
                ttf_bytes.as_deref(),
            )
            .map_err(|e| e.to_string())?;
        self.commit_bytes_to_session(&req.target, req.output_path.as_deref(), new_bytes)
            .await?;
        ok_json(&serde_json::json!({ "font": req.font_name, "count": req.object_indices.len() }))
    }

    #[tool(description = "Transform visual page objects as a group (translate, scale, rotate, flip_h, flip_v, align, set_bounds, delete)")]
    pub async fn pdf_transform_objects(&self, Parameters(req): Parameters<TransformObjectsReq>) -> Result<String, String> {
        let op = match req.operation.to_ascii_lowercase().as_str() {
            "translate" => ObjectTransform::Translate {
                dx_pt: req.dx_pt.unwrap_or(0.0),
                dy_pt: req.dy_pt.unwrap_or(0.0),
            },
            "scale" => ObjectTransform::Scale {
                sx: req.sx.unwrap_or(1.0) as f32,
                sy: req.sy.unwrap_or(1.0) as f32,
            },
            "rotate" => ObjectTransform::RotateDeg(req.angle_deg.unwrap_or(0.0)),
            "flip_h" => ObjectTransform::FlipHorizontal,
            "flip_v" => ObjectTransform::FlipVertical,
            "align" => {
                let edge = match req.align_edge.as_deref().unwrap_or("left").to_ascii_lowercase().as_str() {
                    "right" => AlignEdge::Right,
                    "top" => AlignEdge::Top,
                    "bottom" => AlignEdge::Bottom,
                    "center_h" => AlignEdge::CenterH,
                    "center_v" => AlignEdge::CenterV,
                    _ => AlignEdge::Left,
                };
                ObjectTransform::Align(edge)
            }
            "set_bounds" => {
                let [x_pt, y_pt, width_pt, height_pt] = req
                    .bounds_pt
                    .ok_or("set_bounds requires bounds_pt=[x,y,w,h]")?;
                ObjectTransform::SetBounds {
                    x_pt,
                    y_pt,
                    width_pt,
                    height_pt,
                }
            }
            "delete" => ObjectTransform::Delete,
            other => return Err(format!("Unknown transform operation '{other}'")),
        };
        let bytes = self.export_bytes_for_target(&req.target).await?;
        let renderer = HybridRenderer::new();
        let new_bytes = renderer
            .transform_page_objects(&bytes, req.page_index, &req.object_indices, op)
            .map_err(|e| e.to_string())?;
        self.commit_bytes_to_session(&req.target, req.output_path.as_deref(), new_bytes)
            .await?;
        ok_json(&serde_json::json!({ "transformed": req.object_indices.len(), "operation": req.operation }))
    }

    #[tool(description = "Extract a visual image object by index in raw, transparent_png, or white_bg_png mode")]
    pub async fn pdf_extract_image_mode(&self, Parameters(req): Parameters<ExtractVisualImageReq>) -> Result<String, String> {
        let mode = match req.mode.as_deref().unwrap_or("raw").to_ascii_lowercase().as_str() {
            "transparent" | "transparent_png" => ImageExtractMode::ProcessedTransparent,
            "white" | "white_bg" | "white_bg_png" => ImageExtractMode::ProcessedWhiteBg,
            _ => ImageExtractMode::RawOriginal,
        };
        let bytes = self.export_bytes_for_target(&req.target).await?;
        let renderer = HybridRenderer::new();
        let ext = renderer
            .extract_visual_image(&bytes, req.page_index, req.object_index, mode)
            .map_err(|e| e.to_string())?;
        if let Some(out) = &req.output_path {
            atomic_write(Path::new(out), &ext.bytes).map_err(|e| e.to_string())?;
            ok_json(&serde_json::json!({
                "output_path": out,
                "extension": ext.extension,
                "width": ext.width,
                "height": ext.height,
                "has_transparency": ext.has_transparency,
                "bytes": ext.bytes.len()
            }))
        } else {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&ext.bytes);
            ok_json(&serde_json::json!({
                "extension": ext.extension,
                "width": ext.width,
                "height": ext.height,
                "has_transparency": ext.has_transparency,
                "base64": b64
            }))
        }
    }

    #[tool(description = "Scan QR codes and 1D/2D barcodes in an image object, page region, or whole PDF page")]
    pub async fn pdf_scan_codes(&self, Parameters(req): Parameters<ScanCodesReq>) -> Result<String, String> {
        let bytes = self.export_bytes_for_target(&req.target).await?;
        let renderer = HybridRenderer::new();
        let mut codes = Vec::new();
        let dpi = req.dpi.unwrap_or(300).clamp(96, 400);

        if let Some(obj_idx) = req.object_index {
            for mode in [ImageExtractMode::RawOriginal, ImageExtractMode::ProcessedWhiteBg] {
                if let Ok(ext) = renderer.extract_visual_image(&bytes, req.page_index, obj_idx, mode) {
                    codes.extend(scan_codes_in_bytes(&ext.bytes));
                }
            }
            if codes.is_empty() {
                if let Ok(layout) = renderer.inspect_page_visual_objects(&bytes, req.page_index) {
                    if let Some(vo) = layout.objects.into_iter().find(|o| o.object_index == obj_idx) {
                        if let Ok(found) = renderer.scan_region_codes(
                            &bytes,
                            req.page_index,
                            [vo.x_pt, vo.y_pt, vo.width_pt.max(8.0), vo.height_pt.max(8.0)],
                            dpi,
                        ) {
                            codes.extend(found);
                        }
                    }
                }
            }
        } else if let Some(crop) = req.crop_rect_pt {
            let found = renderer
                .scan_region_codes(&bytes, req.page_index, crop, dpi)
                .map_err(|e| e.to_string())?;
            codes.extend(found);
        } else {
            let frame = renderer
                .render_page_at_dpi(&bytes, req.page_index, dpi, false)
                .map_err(|e| e.to_string())?;
            codes.extend(scan_codes_in_rgba(frame.width, frame.height, &frame.rgba));
        }

        let mut deduped: Vec<pede_ef_core::ops::codes::DecodedCode> = Vec::new();
        for c in codes {
            if !deduped.iter().any(|x| x.format == c.format && x.text == c.text) {
                deduped.push(c);
            }
        }
        ok_json(&serde_json::json!({ "count": deduped.len(), "codes": deduped }))
    }

    #[tool(description = "Measure exact distance, delta X/Y, and angle between two PDF points or two visual objects in mm, cm, in, pt, or px")]
    pub async fn pdf_measure(&self, Parameters(req): Parameters<MeasureReq>) -> Result<String, String> {
        let (a, b) = if let (Some(p1), Some(p2)) = (req.p1_pt, req.p2_pt) {
            ((p1[0], p1[1]), (p2[0], p2[1]))
        } else if let (Some(target), Some(pg), Some(oa), Some(ob)) = (
            req.target.as_deref(),
            req.page_index,
            req.object_index_a,
            req.object_index_b,
        ) {
            let bytes = self.export_bytes_for_target(target).await?;
            let renderer = HybridRenderer::new();
            let layout = renderer
                .inspect_page_visual_objects(&bytes, pg)
                .map_err(|e| e.to_string())?;
            let va = layout
                .objects
                .iter()
                .find(|o| o.object_index == oa)
                .ok_or_else(|| format!("object {oa} not found"))?;
            let vb = layout
                .objects
                .iter()
                .find(|o| o.object_index == ob)
                .ok_or_else(|| format!("object {ob} not found"))?;
            (
                (va.x_pt + va.width_pt * 0.5, va.y_pt + va.height_pt * 0.5),
                (vb.x_pt + vb.width_pt * 0.5, vb.y_pt + vb.height_pt * 0.5),
            )
        } else {
            return Err("provide p1_pt & p2_pt, or target + page_index + object_index_a & object_index_b".into());
        };

        let dx_pt = (b.0 - a.0).abs();
        let dy_pt = (b.1 - a.1).abs();
        let dist_pt = dx_pt.hypot(dy_pt);
        let unit = req.unit.as_deref().unwrap_or("mm").to_ascii_lowercase();
        let pt_per_unit = match unit.as_str() {
            "cm" => 72.0 / 2.54,
            "in" => 72.0,
            "pt" => 1.0,
            "px" => 72.0 / 96.0,
            _ => 72.0 / 25.4,
        };
        let angle_deg = (b.1 - a.1).atan2(b.0 - a.0).to_degrees();
        ok_json(&serde_json::json!({
            "unit": unit,
            "distance": dist_pt / pt_per_unit,
            "dx": dx_pt / pt_per_unit,
            "dy": dy_pt / pt_per_unit,
            "distance_pt": dist_pt,
            "distance_px_96dpi": dist_pt * 96.0 / 72.0,
            "angle_deg": angle_deg
        }))
    }

    #[tool(description = "Execute a batch of multiple PDF mutations in one round-trip to minimize agent latency and token usage")]
    pub async fn pdf_batch(&self, Parameters(req): Parameters<BatchReq>) -> Result<String, String> {
        let count = req.ops.len();
        self.with_doc_and_save(&req.target, req.output_path.as_deref(), |h| {
            let doc = h.ensure_loaded_doc().map_err(|e| e.to_string())?;
            for op in req.ops {
                match op {
                    BatchOp::RotatePages { pages, delta_degrees } => {
                        rotate_pages(doc, &pages, delta_degrees).map_err(|e| e.to_string())?;
                    }
                    BatchOp::SetOrientation { pages, orientation } => {
                        let ori = match orientation.to_ascii_lowercase().as_str() {
                            "landscape" => Orientation::Landscape,
                            _ => Orientation::Portrait,
                        };
                        set_orientation(doc, &pages, ori).map_err(|e| e.to_string())?;
                    }
                    BatchOp::ResizePages {
                        pages,
                        paper_size,
                        width_pt,
                        height_pt,
                        mode,
                    } => {
                        let p = parse_paper(&paper_size, width_pt, height_pt)?;
                        let m = parse_resize_mode(mode.as_deref());
                        resize_pages(doc, &pages, p, m).map_err(|e| e.to_string())?;
                    }
                    BatchOp::DeletePages { pages } => {
                        delete_pages(doc, &pages).map_err(|e| e.to_string())?;
                    }
                    BatchOp::SetMetadata {
                        title,
                        author,
                        subject,
                        keywords,
                    } => {
                        let mut m = read_metadata(doc);
                        if title.is_some() { m.title = title; }
                        if author.is_some() { m.author = author; }
                        if subject.is_some() { m.subject = subject; }
                        if keywords.is_some() { m.keywords = keywords; }
                        write_metadata(doc, &m).map_err(|e| e.to_string())?;
                    }
                    BatchOp::AddTextBox {
                        page_index,
                        x_pt,
                        y_pt,
                        width_pt,
                        height_pt,
                        text,
                        font_name,
                        font_size,
                        color_rgb,
                    } => {
                        let spec = TextBoxSpec {
                            x_pt,
                            y_pt,
                            width_pt,
                            height_pt,
                            text,
                            font_name: font_name.unwrap_or_else(|| "Helvetica".into()),
                            font_size: font_size.unwrap_or(12.0),
                            color_rgb: color_rgb.unwrap_or([0, 0, 0]),
                            bg_color_rgb: None,
                            border_color_rgb: None,
                            rotation_deg: 0.0,
                            align: TextAlign::Left,
                        };
                        add_text_box(doc, page_index, &spec).map_err(|e| e.to_string())?;
                    }
                    BatchOp::AddWatermarkText {
                        pages,
                        text,
                        font_size_pt,
                        angle_deg,
                        opacity,
                    } => {
                        let total = pede_ef_core::ops::page_ids(doc).len();
                        let pg_list: Vec<usize> = match pages {
                            Some(v) if !v.is_empty() => v.into_iter().filter(|&i| i < total).collect(),
                            _ => (0..total).collect(),
                        };
                        let spec = WatermarkSpec {
                            source: WatermarkSource::Text {
                                text,
                                font_name: "Helvetica-Bold".into(),
                                font_size_pt: font_size_pt.unwrap_or(40.0),
                                color_rgb: [120, 128, 145],
                            },
                            angle_deg: angle_deg.unwrap_or(35.0),
                            opacity: opacity.unwrap_or(0.25),
                            ..Default::default()
                        };
                        apply_watermark(doc, &pg_list, &spec).map_err(|e| e.to_string())?;
                    }
                    BatchOp::AddLink {
                        page_index,
                        rect,
                        uri,
                        goto_page,
                    } => {
                        let target_link = if let Some(u) = uri {
                            LinkTarget::Uri(u)
                        } else if let Some(p) = goto_page {
                            LinkTarget::GoToPage(p)
                        } else {
                            return Err("batch add_link requires uri or goto_page".into());
                        };
                        add_link(doc, page_index, rect, target_link).map_err(|e| e.to_string())?;
                    }
                }
            }
            h.refresh_pages();
            ok_json(&serde_json::json!({ "executed_ops": count, "page_count": h.pages.len() }))
        })
        .await
    }
}

fn parse_shape_kind(s: &str) -> Result<ShapeKind, String> {
    match s.to_ascii_lowercase().as_str() {
        "rect" | "rectangle" => Ok(ShapeKind::Rect),
        "rounded" | "rounded_rect" => Ok(ShapeKind::RoundedRect),
        "ellipse" | "circle" => Ok(ShapeKind::Ellipse),
        "triangle" => Ok(ShapeKind::Triangle),
        "diamond" => Ok(ShapeKind::Diamond),
        "pentagon" => Ok(ShapeKind::Pentagon),
        "hexagon" => Ok(ShapeKind::Hexagon),
        "star" => Ok(ShapeKind::Star),
        "line" => Ok(ShapeKind::Line),
        "arrow" => Ok(ShapeKind::Arrow),
        "double_arrow" => Ok(ShapeKind::DoubleArrow),
        other => Err(format!("unknown shape_kind '{other}'")),
    }
}

#[allow(clippy::too_many_arguments)]
fn mcp_object_matches(
    o: &pede_ef_render::VisualPageObject,
    target_kind: &str,
    match_mode: &str,
    query: &str,
    case_sensitive: bool,
    font_filter: &str,
    size_min: Option<f32>,
    size_max: Option<f32>,
    color_rgb: Option<[u8; 3]>,
    image_sig: Option<u64>,
) -> bool {
    let kind_ok = match target_kind.to_ascii_lowercase().as_str() {
        "text" => o.kind == VisualObjectKind::Text,
        "image" => o.kind == VisualObjectKind::Image,
        "vector" | "path" => o.kind == VisualObjectKind::Path,
        _ => true,
    };
    if !kind_ok || !o.visible {
        return false;
    }
    let close_col = |rgba: [u8; 4], rgb: [u8; 3]| {
        (rgba[0] as i16 - rgb[0] as i16).abs() <= 14
            && (rgba[1] as i16 - rgb[1] as i16).abs() <= 14
            && (rgba[2] as i16 - rgb[2] as i16).abs() <= 14
    };
    match match_mode.to_ascii_lowercase().as_str() {
        "font" | "font_name" => {
            let f = font_filter.trim().to_ascii_lowercase();
            f.is_empty()
                || o.font_name
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains(&f)
        }
        "size" | "font_size" => {
            let sz = o.font_size_pt.unwrap_or(12.0);
            size_min.is_none_or(|m| sz >= m - 0.1) && size_max.is_none_or(|m| sz <= m + 0.1)
        }
        "color" => match color_rgb {
            Some(rgb) => o.fill_rgba.is_some_and(|c| close_col(c, rgb))
                || o.stroke_rgba.is_some_and(|c| close_col(c, rgb)),
            None => true,
        },
        "object_name" => {
            let q = query.trim().trim_start_matches('#').to_ascii_lowercase();
            q.is_empty()
                || format!("{}", o.object_index).contains(&q)
                || format!("{:.0}x{:.0}", o.width_pt, o.height_pt).contains(&q)
        }
        _ => {
            if let Some(sig) = image_sig {
                return o.kind == VisualObjectKind::Image && o.image_signature == Some(sig);
            }
            if query.trim().is_empty() {
                return true;
            }
            let txt = o.text.as_deref().unwrap_or("");
            if case_sensitive {
                txt.contains(query)
            } else {
                txt.to_ascii_lowercase().contains(&query.to_ascii_lowercase())
            }
        }
    }
}

fn replace_ci(src: &str, query: &str, rep: &str) -> String {
    let ls = src.to_ascii_lowercase();
    let lq = query.to_ascii_lowercase();
    if ls.len() != src.len() || lq.is_empty() {
        return src.replace(query, rep);
    }
    let mut out = String::with_capacity(src.len());
    let mut pos = 0;
    while let Some(idx) = ls[pos..].find(&lq) {
        out.push_str(&src[pos..pos + idx]);
        out.push_str(rep);
        pos += idx + query.len();
    }
    out.push_str(&src[pos..]);
    out
}

#[tool_handler(
    name = "pede-ef",
    version = "0.3.0",
    instructions = "pede-ef high-performance Rust PDF MCP server. Token rules: call pdf_guide first if unsure; call pdf_open once & reuse session_id; pass kind/limit/pages filters to inspect calls; batch edits via pdf_batch or pdf_replace; prefer output_path over base64; coords are PDF pt (72pt=1in, 25.4/72 mm) from bottom-left."
)]
impl ServerHandler for PedeEfMcpServer {}

pub async fn run_stdio() -> anyhow::Result<()> {
    let server = PedeEfMcpServer::new();
    let running = rmcp::serve_server(server, rmcp::transport::stdio()).await?;
    running.waiting().await?;
    Ok(())
}
