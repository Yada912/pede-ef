pub mod cache;
pub mod fallback;
pub mod glyph_atlas;
pub mod glyph_font;
pub mod ocr;
pub mod worker;

pub use cache::{CacheStats, CachedFrame, RenderCache, TileCacheKey};
pub use glyph_atlas::{
    build_glyph_atlas_from_ocr, clone_background_patch_for_rect, render_atlas_text_to_png,
    CroppedGlyphSprite, ScannedGlyphAtlas,
};
pub use glyph_font::{
    extract_char_bitmaps_from_ocr, generate_scanned_glyph_ttf, BinaryGlyph, SynthesizedFont,
};
pub use ocr::{
    arrange_and_style_ocr_blocks, available_ocr_languages, infer_ocr_font_name,
    suggest_similar_fonts, BoxOcrResult, BoxOcrWord, OcrAtlasFieldMeta, OcrMode, OcrOptions,
    OcrPageReport, OcrTextBlock, OcrWordBox, RawOcrLine,
};
pub use worker::{RenderJob, RenderOutput, RenderWorker};

use lopdf::Document;
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisualObjectKind {
    Text,
    Image,
    Path,
    Form,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerOrderOp {
    BringToFront,
    SendToBack,
    BringForward,
    SendBackward,
    MoveToIndex(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageImageFormat {
    Png,
    Jpeg,
    WebP,
    Bmp,
    Tiff,
    Ico,
    Tga,
}

impl PageImageFormat {
    pub fn all() -> &'static [PageImageFormat] {
        &[
            PageImageFormat::Png,
            PageImageFormat::Jpeg,
            PageImageFormat::WebP,
            PageImageFormat::Bmp,
            PageImageFormat::Tiff,
            PageImageFormat::Ico,
            PageImageFormat::Tga,
        ]
    }

    pub fn extension(self) -> &'static str {
        match self {
            PageImageFormat::Png => "png",
            PageImageFormat::Jpeg => "jpg",
            PageImageFormat::WebP => "webp",
            PageImageFormat::Bmp => "bmp",
            PageImageFormat::Tiff => "tiff",
            PageImageFormat::Ico => "ico",
            PageImageFormat::Tga => "tga",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PageImageFormat::Png => "PNG (.png)",
            PageImageFormat::Jpeg => "JPEG (.jpg)",
            PageImageFormat::WebP => "WebP (.webp)",
            PageImageFormat::Bmp => "BMP (.bmp)",
            PageImageFormat::Tiff => "TIFF (.tiff)",
            PageImageFormat::Ico => "ICO (.ico)",
            PageImageFormat::Tga => "TGA (.tga)",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::WebP),
            "bmp" => Some(Self::Bmp),
            "tif" | "tiff" => Some(Self::Tiff),
            "ico" => Some(Self::Ico),
            "tga" => Some(Self::Tga),
            _ => None,
        }
    }
}

pub fn pick_builtin_pdfium_font(doc: &mut PdfDocument<'_>, name: &str) -> PdfFontToken {
    let l = name.to_ascii_lowercase();
    let bold = l.contains("bold");
    let italic = l.contains("italic") || l.contains("oblique");
    let fm = doc.fonts_mut();
    if l.contains("courier") || l.contains("mono") || l.contains("consolas") {
        match (bold, italic) {
            (true, true) => fm.courier_bold_oblique(),
            (true, false) => fm.courier_bold(),
            (false, true) => fm.courier_oblique(),
            (false, false) => fm.courier(),
        }
    } else if l.contains("times") || l.contains("serif") || l.contains("georgia") || l.contains("cambria") || l.contains("garamond") {
        match (bold, italic) {
            (true, true) => fm.times_bold_italic(),
            (true, false) => fm.times_bold(),
            (false, true) => fm.times_italic(),
            (false, false) => fm.times_roman(),
        }
    } else {
        match (bold, italic) {
            (true, true) => fm.helvetica_bold_oblique(),
            (true, false) => fm.helvetica_bold(),
            (false, true) => fm.helvetica_oblique(),
            (false, false) => fm.helvetica(),
        }
    }
}

pub fn compute_layer_permutation(
    count: usize,
    selected_indices: &[usize],
    op: LayerOrderOp,
) -> (Vec<usize>, Vec<usize>) {
    if count == 0 {
        return (Vec::new(), Vec::new());
    }
    let mut order: Vec<usize> = (0..count).collect();
    let sel_set: BTreeSet<usize> = selected_indices.iter().copied().filter(|&i| i < count).collect();
    if sel_set.is_empty() {
        return (order, Vec::new());
    }
    let is_sel = |v: usize| sel_set.contains(&v);

    match op {
        LayerOrderOp::BringToFront => {
            let mut rest: Vec<usize> = order.iter().copied().filter(|&v| !is_sel(v)).collect();
            let sel_vals: Vec<usize> = order.iter().copied().filter(|&v| is_sel(v)).collect();
            rest.extend(sel_vals);
            order = rest;
        }
        LayerOrderOp::SendToBack => {
            let mut next: Vec<usize> = order.iter().copied().filter(|&v| is_sel(v)).collect();
            next.extend(order.iter().copied().filter(|&v| !is_sel(v)));
            order = next;
        }
        LayerOrderOp::BringForward => {
            for pos in (0..count.saturating_sub(1)).rev() {
                if is_sel(order[pos]) && !is_sel(order[pos + 1]) {
                    order.swap(pos, pos + 1);
                }
            }
        }
        LayerOrderOp::SendBackward => {
            for pos in 1..count {
                if is_sel(order[pos]) && !is_sel(order[pos - 1]) {
                    order.swap(pos, pos - 1);
                }
            }
        }
        LayerOrderOp::MoveToIndex(target) => {
            let sel_vals: Vec<usize> = order.iter().copied().filter(|&v| is_sel(v)).collect();
            let mut rest: Vec<usize> = order.iter().copied().filter(|&v| !is_sel(v)).collect();
            let insert_at = target.min(rest.len());
            for (offset, v) in sel_vals.into_iter().enumerate() {
                rest.insert((insert_at + offset).min(rest.len()), v);
            }
            order = rest;
        }
    }

    let new_selected: Vec<usize> = order
        .iter()
        .enumerate()
        .filter_map(|(new_idx, orig)| is_sel(*orig).then_some(new_idx))
        .collect();
    (order, new_selected)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualPageObject {
    pub object_index: usize,
    pub kind: VisualObjectKind,
    /// Bottom-left X in PDF points.
    pub x_pt: f64,
    /// Bottom-left Y in PDF points (standard PDF coordinate system).
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub text: Option<String>,
    pub font_name: Option<String>,
    pub font_size_pt: Option<f32>,
    pub visible: bool,
    pub has_embedded_font: bool,
    pub fill_rgba: Option<[u8; 4]>,
    pub stroke_rgba: Option<[u8; 4]>,
    pub stroke_width_pt: f32,
    pub is_filled: bool,
    pub is_stroked: bool,
    pub rotation_deg: f32,
    pub image_signature: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ObjectStyleUpdate {
    pub fill_rgba: Option<[u8; 4]>,
    pub fill_enabled: Option<bool>,
    pub stroke_rgba: Option<[u8; 4]>,
    pub stroke_enabled: Option<bool>,
    pub stroke_width_pt: Option<f32>,
    pub font_size_pt: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rect,
    RoundedRect,
    Ellipse,
    Triangle,
    Diamond,
    Pentagon,
    Hexagon,
    Star,
    Line,
    Arrow,
    DoubleArrow,
}

impl ShapeKind {
    pub fn all() -> &'static [ShapeKind] {
        &[
            ShapeKind::Rect,
            ShapeKind::RoundedRect,
            ShapeKind::Ellipse,
            ShapeKind::Triangle,
            ShapeKind::Diamond,
            ShapeKind::Pentagon,
            ShapeKind::Hexagon,
            ShapeKind::Star,
            ShapeKind::Line,
            ShapeKind::Arrow,
            ShapeKind::DoubleArrow,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Rect => "Rectangle",
            ShapeKind::RoundedRect => "Rounded",
            ShapeKind::Ellipse => "Ellipse",
            ShapeKind::Triangle => "Triangle",
            ShapeKind::Diamond => "Diamond",
            ShapeKind::Pentagon => "Pentagon",
            ShapeKind::Hexagon => "Hexagon",
            ShapeKind::Star => "Star",
            ShapeKind::Line => "Line",
            ShapeKind::Arrow => "Arrow",
            ShapeKind::DoubleArrow => "2-Way Arrow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeSpec {
    pub kind: ShapeKind,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub fill_rgba: Option<[u8; 4]>,
    pub stroke_rgba: Option<[u8; 4]>,
    pub stroke_width_pt: f32,
    #[serde(default)]
    pub corner_radius_pt: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageExtractMode {
    /// Original embedded stream bytes (JPEG/JP2) or unmasked raw image PNG.
    RawOriginal,
    /// Processed RGBA PNG with PDF transparency (`/SMask`) preserved.
    ProcessedTransparent,
    /// Processed RGB PNG flattened onto opaque white background.
    ProcessedWhiteBg,
}

#[derive(Debug, Clone)]
pub struct ExtractedVisualImage {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub width: u32,
    pub height: u32,
    pub has_transparency: bool,
    pub filters: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PageVisualLayout {
    pub page_index: usize,
    pub width_pt: f64,
    pub height_pt: f64,
    pub objects: Vec<VisualPageObject>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignEdge {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ObjectTransform {
    Translate { dx_pt: f64, dy_pt: f64 },
    Scale { sx: f32, sy: f32 },
    RotateDeg(f32),
    FlipHorizontal,
    FlipVertical,
    Align(AlignEdge),
    SetBounds {
        x_pt: f64,
        y_pt: f64,
        width_pt: f64,
        height_pt: f64,
    },
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextEditOutcome {
    pub applied_text: String,
    pub missing_chars: Vec<char>,
    pub used_original_font: bool,
    pub font_name: String,
}

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("PDF render error: {0}")]
    Render(String),
    #[error("Core PDF error: {0}")]
    Core(#[from] pede_ef_core::CoreError),
}

static PDFIUM_INIT: OnceLock<Option<String>> = OnceLock::new();
static PDFIUM_INSTANCE: OnceLock<Mutex<Pdfium>> = OnceLock::new();

struct SendRawBindings(Box<dyn PdfiumLibraryBindings>);
unsafe impl Send for SendRawBindings {}
static PDFIUM_RAW: OnceLock<Mutex<SendRawBindings>> = OnceLock::new();

pub struct HybridRenderer {
    pdfium_available: bool,
    pdfium_path: Option<String>,
}

impl HybridRenderer {
    pub fn new() -> Self {
        let found = PDFIUM_INIT.get_or_init(|| {
            for candidate in candidate_pdfium_paths() {
                if candidate.is_file() {
                    if let Ok(bindings) = Pdfium::bind_to_library(&candidate) {
                        if let Ok(raw_b) = Pdfium::bind_to_library(&candidate) {
                            let _ = PDFIUM_RAW.set(Mutex::new(SendRawBindings(raw_b)));
                        }
                        let _ = PDFIUM_INSTANCE.set(Mutex::new(Pdfium::new(bindings)));
                        return Some(candidate.to_string_lossy().into_owned());
                    }
                }
            }
            if let Ok(bindings) = Pdfium::bind_to_system_library() {
                if let Ok(raw_b) = Pdfium::bind_to_system_library() {
                    let _ = PDFIUM_RAW.set(Mutex::new(SendRawBindings(raw_b)));
                }
                let _ = PDFIUM_INSTANCE.set(Mutex::new(Pdfium::new(bindings)));
                return Some("system pdfium".to_string());
            }
            None
        });

        Self {
            pdfium_available: found.is_some() && PDFIUM_INSTANCE.get().is_some(),
            pdfium_path: found.clone(),
        }
    }

    pub fn is_pdfium_active(&self) -> bool {
        self.pdfium_available
    }

    pub fn pdfium_source(&self) -> Option<&str> {
        self.pdfium_path.as_deref()
    }

    pub fn render_page_bytes(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        zoom: f32,
    ) -> Result<CachedFrame, RenderError> {
        if let Some(lock) = PDFIUM_INSTANCE.get() {
            if let Ok(pdfium) = lock.lock() {
                if let Ok(doc) = pdfium.load_pdf_from_byte_slice(pdf_bytes, None) {
                    if let Ok(page) = doc.pages().get(page_index as PdfPageIndex) {
                        let scale = zoom.clamp(0.1, 12.0) * 96.0 / 72.0;
                        let target_w = (page.width().value * scale).round().clamp(16.0, 8192.0) as i32;
                        let target_h = (page.height().value * scale).round().clamp(16.0, 8192.0) as i32;
                        let cfg = PdfRenderConfig::new()
                            .set_fixed_size(target_w, target_h)
                            .set_reverse_byte_order(true);
                        if let Ok(bitmap) = page.render_with_config(&cfg) {
                            let rgba = bitmap.as_raw_bytes();
                            return Ok(CachedFrame {
                                width: bitmap.width() as u32,
                                height: bitmap.height() as u32,
                                rgba,
                                used_pdfium: true,
                            });
                        }
                    }
                }
            }
        }

        let doc = Document::load_mem(pdf_bytes).map_err(pede_ef_core::CoreError::from)?;
        Ok(fallback::render_wireframe_page(&doc, page_index, zoom))
    }

    /// Renders ONLY the requested viewport tile `[tile_x, tile_y, tile_w, tile_h]` at `zoom`
    /// using PDFium origin offset + fixed tile bitmap size so high-zoom blueprints stay fast.
    pub fn render_tile_bytes(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        zoom: f32,
        tile_rect_px: [u32; 4],
    ) -> Result<CachedFrame, RenderError> {
        let [tx, ty, tw, th] = tile_rect_px;
        let tw = tw.clamp(16, 4096) as i32;
        let th = th.clamp(16, 4096) as i32;

        if let Some(lock) = PDFIUM_INSTANCE.get() {
            if let Ok(pdfium) = lock.lock() {
                if let Ok(doc) = pdfium.load_pdf_from_byte_slice(pdf_bytes, None) {
                    if let Ok(page) = doc.pages().get(page_index as PdfPageIndex) {
                        let scale = zoom.clamp(0.1, 12.0) * 96.0 / 72.0;
                        let cfg = PdfRenderConfig::new()
                            .set_fixed_size(tw, th)
                            .scale_page_by_factor(scale)
                            .set_origin(-(tx as i32), -(ty as i32))
                            .set_reverse_byte_order(true);
                        if let Ok(bitmap) = page.render_with_config(&cfg) {
                            let rgba = bitmap.as_raw_bytes();
                            return Ok(CachedFrame {
                                width: bitmap.width() as u32,
                                height: bitmap.height() as u32,
                                rgba,
                                used_pdfium: true,
                            });
                        }
                    }
                }
            }
        }

        self.render_page_bytes(pdf_bytes, page_index, zoom)
    }

    pub fn render_thumbnail_bytes(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        max_px: u32,
    ) -> Result<CachedFrame, RenderError> {
        if let Some(lock) = PDFIUM_INSTANCE.get() {
            if let Ok(pdfium) = lock.lock() {
                if let Ok(doc) = pdfium.load_pdf_from_byte_slice(pdf_bytes, None) {
                    if let Ok(page) = doc.pages().get(page_index as PdfPageIndex) {
                        let pw = page.width().value.max(1.0);
                        let ph = page.height().value.max(1.0);
                        let scale = (max_px.clamp(32, 512) as f32) / pw.max(ph);
                        let cfg = PdfRenderConfig::new()
                            .set_target_width((pw * scale).round().max(1.0) as i32)
                            .set_target_height((ph * scale).round().max(1.0) as i32)
                            .set_reverse_byte_order(true);
                        if let Ok(bitmap) = page.render_with_config(&cfg) {
                            let rgba = bitmap.as_raw_bytes();
                            return Ok(CachedFrame {
                                width: bitmap.width() as u32,
                                height: bitmap.height() as u32,
                                rgba,
                                used_pdfium: true,
                            });
                        }
                    }
                }
            }
        }

        let doc = Document::load_mem(pdf_bytes).map_err(pede_ef_core::CoreError::from)?;
        Ok(fallback::render_wireframe_page(&doc, page_index, 0.25))
    }

    /// Inspect every visible object on `page_index` using PDFium's exact layout
    /// bounds (skipping invisible `3 Tr` / OCR text layers), or fall back to
    /// `pede-ef-core` stream inspection when PDFium is unavailable.
    pub fn inspect_page_visual_objects(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
    ) -> Result<PageVisualLayout, RenderError> {
        if self.pdfium_available {
            if let Some(mutex) = PDFIUM_INSTANCE.get() {
                if let Ok(pdfium) = mutex.lock() {
                    if let Ok(doc) = pdfium.load_pdf_from_byte_slice(pdf_bytes, None) {
                        if let Ok(page) = doc.pages().get(page_index as PdfPageIndex) {
                            let width_pt = page.width().value as f64;
                            let height_pt = page.height().value as f64;
                            let mut objects = Vec::new();
                            for (object_index, obj) in page.objects().iter().enumerate() {
                                let bounds = match obj.bounds() {
                                    Ok(q) => q.to_rect(),
                                    Err(_) => continue,
                                };
                                let x_pt = bounds.left().value as f64;
                                let y_pt = bounds.bottom().value as f64;
                                let w_pt = bounds.width().value as f64;
                                let h_pt = bounds.height().value as f64;
                                if w_pt < 0.05 && h_pt < 0.05 {
                                    continue;
                                }
                                let fill_rgba = obj
                                    .fill_color()
                                    .ok()
                                    .map(|c| [c.red(), c.green(), c.blue(), c.alpha()]);
                                let stroke_rgba = obj
                                    .stroke_color()
                                    .ok()
                                    .map(|c| [c.red(), c.green(), c.blue(), c.alpha()]);
                                let stroke_width_pt =
                                    obj.stroke_width().map(|w| w.value).unwrap_or(1.0);
                                let rotation_deg = obj
                                    .matrix()
                                    .map(|m| m.b().atan2(m.a()).to_degrees())
                                    .unwrap_or(0.0);

                                match obj {
                                    PdfPageObject::Text(text_obj) => {
                                        let mode = text_obj.render_mode();
                                        if matches!(
                                            mode,
                                            PdfPageTextRenderMode::Invisible
                                                | PdfPageTextRenderMode::InvisibleClipping
                                        ) {
                                            continue;
                                        }
                                        let text = text_obj.text();
                                        if text.trim().is_empty() {
                                            continue;
                                        }
                                        let font = text_obj.font();
                                        let font_name = font.name();
                                        let has_embedded_font = font.is_embedded().unwrap_or(false);
                                        let font_size_pt = text_obj.scaled_font_size().value;
                                        objects.push(VisualPageObject {
                                            object_index,
                                            kind: VisualObjectKind::Text,
                                            x_pt,
                                            y_pt,
                                            width_pt: w_pt,
                                            height_pt: h_pt,
                                            text: Some(text),
                                            font_name: Some(font_name),
                                            font_size_pt: Some(font_size_pt),
                                            visible: true,
                                            has_embedded_font,
                                            fill_rgba,
                                            stroke_rgba,
                                            stroke_width_pt,
                                            is_filled: true,
                                            is_stroked: false,
                                            rotation_deg,
                                            image_signature: None,
                                        });
                                    }
                                    PdfPageObject::Image(img_obj) => {
                                        let sig = img_obj
                                            .get_raw_image_data()
                                            .ok()
                                            .map(|raw| fnv1a_sample_hash(&raw));
                                        objects.push(VisualPageObject {
                                            object_index,
                                            kind: VisualObjectKind::Image,
                                            x_pt,
                                            y_pt,
                                            width_pt: w_pt,
                                            height_pt: h_pt,
                                            text: None,
                                            font_name: None,
                                            font_size_pt: None,
                                            visible: true,
                                            has_embedded_font: false,
                                            fill_rgba: None,
                                            stroke_rgba: None,
                                            stroke_width_pt: 0.0,
                                            is_filled: false,
                                            is_stroked: false,
                                            rotation_deg,
                                            image_signature: sig,
                                        });
                                    }
                                    PdfPageObject::Path(path_obj) => {
                                        let is_filled = !matches!(
                                            path_obj.fill_mode().unwrap_or(PdfPathFillMode::None),
                                            PdfPathFillMode::None
                                        );
                                        let is_stroked = path_obj.is_stroked().unwrap_or(false);
                                        objects.push(VisualPageObject {
                                            object_index,
                                            kind: VisualObjectKind::Path,
                                            x_pt,
                                            y_pt,
                                            width_pt: w_pt,
                                            height_pt: h_pt,
                                            text: None,
                                            font_name: None,
                                            font_size_pt: None,
                                            visible: true,
                                            has_embedded_font: false,
                                            fill_rgba,
                                            stroke_rgba,
                                            stroke_width_pt,
                                            is_filled,
                                            is_stroked,
                                            rotation_deg,
                                            image_signature: None,
                                        });
                                    }
                                    PdfPageObject::XObjectForm(_) => {
                                        objects.push(VisualPageObject {
                                            object_index,
                                            kind: VisualObjectKind::Form,
                                            x_pt,
                                            y_pt,
                                            width_pt: w_pt,
                                            height_pt: h_pt,
                                            text: None,
                                            font_name: None,
                                            font_size_pt: None,
                                            visible: true,
                                            has_embedded_font: false,
                                            fill_rgba,
                                            stroke_rgba,
                                            stroke_width_pt,
                                            is_filled: true,
                                            is_stroked: false,
                                            rotation_deg,
                                            image_signature: None,
                                        });
                                    }
                                    _ => {}
                                }
                            }
                            return Ok(PageVisualLayout {
                                page_index,
                                width_pt,
                                height_pt,
                                objects,
                            });
                        }
                    }
                }
            }
        }

        // Core stream fallback when PDFium is absent.
        let doc = Document::load_mem(pdf_bytes).map_err(pede_ef_core::CoreError::from)?;
        let (width_pt, height_pt) = pede_ef_core::ops::page_id_at(&doc, page_index)
            .ok()
            .map(|pid| pede_ef_core::ops::page_media_box(&doc, pid))
            .map(|[x0, y0, x1, y1]| ((x1 - x0).abs(), (y1 - y0).abs()))
            .unwrap_or((595.0, 842.0));
        let mut objects = Vec::new();
        if let Ok(runs) = pede_ef_core::ops::text::list_page_text_runs(&doc, page_index) {
            for r in runs {
                objects.push(VisualPageObject {
                    object_index: r.run_index,
                    kind: VisualObjectKind::Text,
                    x_pt: r.x_pt,
                    y_pt: r.y_pt,
                    width_pt: r.est_width_pt.max(16.0),
                    height_pt: (r.font_size * 1.2).max(10.0),
                    text: Some(r.text),
                    font_name: Some(r.font_name),
                    font_size_pt: Some(r.font_size as f32),
                    visible: true,
                    has_embedded_font: false,
                    fill_rgba: Some([0, 0, 0, 255]),
                    stroke_rgba: None,
                    stroke_width_pt: 0.0,
                    is_filled: true,
                    is_stroked: false,
                    rotation_deg: 0.0,
                    image_signature: None,
                });
            }
        }
        if let Ok(imgs) = pede_ef_core::ops::images::list_page_images(&doc, page_index) {
            for (idx, im) in imgs.into_iter().enumerate() {
                let [ix, iy, iw, ih] = im.bbox_pt.unwrap_or([0.0, 0.0, 64.0, 64.0]);
                objects.push(VisualPageObject {
                    object_index: idx,
                    kind: VisualObjectKind::Image,
                    x_pt: ix,
                    y_pt: iy,
                    width_pt: iw.max(1.0),
                    height_pt: ih.max(1.0),
                    text: None,
                    font_name: Some(im.xobject_name),
                    font_size_pt: None,
                    visible: true,
                    has_embedded_font: false,
                    fill_rgba: None,
                    stroke_rgba: None,
                    stroke_width_pt: 0.0,
                    is_filled: false,
                    is_stroked: false,
                    rotation_deg: 0.0,
                    image_signature: None,
                });
            }
        }
        Ok(PageVisualLayout {
            page_index,
            width_pt,
            height_pt,
            objects,
        })
    }

    /// Edit a text object in its original PDF font. Any requested character that
    /// does not exist in that font's embedded `cmap` or existing glyphs is
    /// replaced with a blank `' '`, keeping the original font intact.
    pub fn edit_text_object_in_original_font(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        object_index: usize,
        new_text: &str,
    ) -> Result<(Vec<u8>, TextEditOutcome), RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for font-preserving object edit".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let mut doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

        let outcome = {
            let mut page = doc
                .pages_mut()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;

            let (font_name, is_embedded, cmap_chars, page_font_chars) = {
                let target_ro = page
                    .objects()
                    .get(object_index as PdfPageObjectIndex)
                    .map_err(|e| RenderError::Render(format!("Object {object_index} not found: {e}")))?;
                let t_ro = target_ro
                    .as_text_object()
                    .ok_or_else(|| RenderError::Render(format!("Object {object_index} is not text")))?;
                let font = t_ro.font();
                let fname = font.name();
                let embedded = font.is_embedded().unwrap_or(false);
                let cmap = if embedded {
                    font.data()
                        .ok()
                        .and_then(|bytes| pede_ef_core::ops::fonts::parse_sfnt_cmap_codepoints(&bytes))
                } else {
                    None
                };
                let mut seen = BTreeSet::new();
                for other in page.objects().iter() {
                    if let Some(ot) = other.as_text_object() {
                        if ot.font().name() == fname {
                            seen.extend(ot.text().chars());
                        }
                    }
                }
                (fname, embedded, cmap, seen)
            };

            let mut allowed: BTreeSet<char> = BTreeSet::new();
            allowed.insert(' ');
            if let Some(cmap) = cmap_chars.as_ref().filter(|s| !s.is_empty()) {
                allowed.extend(cmap.iter().copied());
                allowed.extend(page_font_chars.iter().copied());
            } else if is_embedded && !page_font_chars.is_empty() {
                allowed.extend(page_font_chars.iter().copied());
            } else {
                // Non-embedded standard PDF fonts support printable ASCII + seen chars.
                for b in b' '..=b'~' {
                    allowed.insert(b as char);
                }
                allowed.extend(page_font_chars.iter().copied());
            }

            let (sanitized, missing_chars) =
                pede_ef_core::ops::fonts::filter_text_to_existing_glyphs(new_text, &allowed);

            {
                let mut target_obj = page
                    .objects_mut()
                    .get(object_index as PdfPageObjectIndex)
                    .map_err(|e| RenderError::Render(format!("Object {object_index} not found: {e}")))?;
                let text_obj = target_obj
                    .as_text_object_mut()
                    .ok_or_else(|| RenderError::Render(format!("Object {object_index} is not text")))?;
                text_obj
                    .set_text(&sanitized)
                    .map_err(|e| RenderError::Render(format!("Failed to update text: {e}")))?;
            }

            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;

            TextEditOutcome {
                applied_text: sanitized,
                missing_chars,
                used_original_font: true,
                font_name,
            }
        };

        let saved = doc
            .save_to_bytes()
            .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))?;
        Ok((saved, outcome))
    }

    /// Apply Figma-like geometry transforms (translate, scale, rotate, flip,
    /// align, set bounds, delete) to a single page object by index.
    pub fn transform_page_object(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        object_index: usize,
        transform: ObjectTransform,
    ) -> Result<Vec<u8>, RenderError> {
        self.transform_page_objects(pdf_bytes, page_index, &[object_index], transform)
    }

    /// Apply Figma-like geometry transforms to one or more page objects as a group.
    pub fn transform_page_objects(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        object_indices: &[usize],
        transform: ObjectTransform,
    ) -> Result<Vec<u8>, RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for object transforms".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let mut doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

        let unique: Vec<usize> = {
            let set: BTreeSet<usize> = object_indices.iter().copied().collect();
            set.into_iter().collect()
        };
        if unique.is_empty() {
            return Err(RenderError::Render("No target objects provided".into()));
        }

        let mut clip_ops: Vec<(usize, Vec<[f64; 6]>)> = Vec::new();
        {
            let mut page = doc
                .pages_mut()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
            let page_w = page.width().value as f64;
            let page_h = page.height().value as f64;

            if matches!(transform, ObjectTransform::Delete) {
                for &idx in unique.iter().rev() {
                    let obj = page
                        .objects_mut()
                        .get(idx as PdfPageObjectIndex)
                        .map_err(|e| RenderError::Render(format!("Object {idx} not found: {e}")))?;
                    page.objects_mut()
                        .remove_object(obj)
                        .map_err(|e| RenderError::Render(format!("Remove object failed: {e}")))?;
                }
            } else {
                // Collect initial bounds & compute union bounding box across all selected objects
                let mut rects = Vec::with_capacity(unique.len());
                for &idx in &unique {
                    let obj = page
                        .objects()
                        .get(idx as PdfPageObjectIndex)
                        .map_err(|e| RenderError::Render(format!("Object {idx} not found: {e}")))?;
                    let r = obj
                        .bounds()
                        .map(|q| q.to_rect())
                        .map_err(|e| RenderError::Render(format!("Bounds error: {e}")))?;
                    rects.push((
                        idx,
                        r.left().value as f64,
                        r.bottom().value as f64,
                        (r.width().value as f64).max(0.01),
                        (r.height().value as f64).max(0.01),
                    ));
                }

                let (mut ux, mut uy, mut ur, mut ut) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for &(_, bx, by, bw, bh) in &rects {
                    ux = ux.min(bx);
                    uy = uy.min(by);
                    ur = ur.max(bx + bw);
                    ut = ut.max(by + bh);
                }
                let uw = (ur - ux).max(0.01);
                let uh = (ut - uy).max(0.01);
                let ucx = ux + uw * 0.5;
                let ucy = uy + uh * 0.5;

                // Single object aligns to page frame; multi-selection aligns to selection union bounds.
                let (ref_x, ref_y, ref_w, ref_h) = if rects.len() == 1 {
                    (0.0, 0.0, page_w, page_h)
                } else {
                    (ux, uy, uw, uh)
                };

                for &(idx, bx, by, bw, bh) in &rects {
                    let mut obj = page
                        .objects_mut()
                        .get(idx as PdfPageObjectIndex)
                        .map_err(|e| RenderError::Render(format!("Object {idx} not found: {e}")))?;
                    let had_clip = obj.get_clip_path().is_some();
                    let mut mats: Vec<[f64; 6]> = Vec::new();
                    let ocx = bx + bw * 0.5;
                    let ocy = by + bh * 0.5;

                    match transform {
                        ObjectTransform::Translate { dx_pt, dy_pt } => {
                            obj.translate(PdfPoints::new(dx_pt as f32), PdfPoints::new(dy_pt as f32))
                                .map_err(|e| RenderError::Render(format!("Translate failed: {e}")))?;
                            if had_clip {
                                mats.push([1.0, 0.0, 0.0, 1.0, dx_pt, dy_pt]);
                            }
                        }
                        ObjectTransform::Align(edge) => {
                            let (dx, dy) = match edge {
                                AlignEdge::Left => (ref_x - bx, 0.0),
                                AlignEdge::CenterH => (ref_x + (ref_w - bw) * 0.5 - bx, 0.0),
                                AlignEdge::Right => (ref_x + ref_w - bw - bx, 0.0),
                                AlignEdge::Top => (0.0, ref_y + ref_h - bh - by),
                                AlignEdge::CenterV => (0.0, ref_y + (ref_h - bh) * 0.5 - by),
                                AlignEdge::Bottom => (0.0, ref_y - by),
                            };
                            obj.translate(PdfPoints::new(dx as f32), PdfPoints::new(dy as f32))
                                .map_err(|e| RenderError::Render(format!("Align translate failed: {e}")))?;
                            if had_clip {
                                mats.push([1.0, 0.0, 0.0, 1.0, dx, dy]);
                            }
                        }
                        ObjectTransform::Scale { sx, sy } => {
                            let sx = sx.max(0.05);
                            let sy = sy.max(0.05);
                            obj.scale(sx, sy)
                                .map_err(|e| RenderError::Render(format!("Scale failed: {e}")))?;
                            if had_clip {
                                mats.push([sx as f64, 0.0, 0.0, sy as f64, 0.0, 0.0]);
                            }
                            let target_cx = ucx + (ocx - ucx) * sx as f64;
                            let target_cy = ucy + (ocy - ucy) * sy as f64;
                            let (rdx, rdy) = recenter_object(&mut obj, target_cx, target_cy);
                            if had_clip && (rdx.abs() > 1e-6 || rdy.abs() > 1e-6) {
                                mats.push([1.0, 0.0, 0.0, 1.0, rdx, rdy]);
                            }
                        }
                        ObjectTransform::RotateDeg(deg) => {
                            obj.rotate_clockwise_degrees(deg)
                                .map_err(|e| RenderError::Render(format!("Rotate failed: {e}")))?;
                            let rad = -(deg as f64).to_radians();
                            if had_clip {
                                let c = rad.cos();
                                let s = rad.sin();
                                mats.push([c, s, -s, c, 0.0, 0.0]);
                            }
                            let dx = ocx - ucx;
                            let dy = ocy - ucy;
                            let target_cx = ucx + dx * rad.cos() - dy * rad.sin();
                            let target_cy = ucy + dx * rad.sin() + dy * rad.cos();
                            let (rdx, rdy) = recenter_object(&mut obj, target_cx, target_cy);
                            if had_clip && (rdx.abs() > 1e-6 || rdy.abs() > 1e-6) {
                                mats.push([1.0, 0.0, 0.0, 1.0, rdx, rdy]);
                            }
                        }
                        ObjectTransform::FlipHorizontal => {
                            obj.flip_horizontally()
                                .map_err(|e| RenderError::Render(format!("Flip H failed: {e}")))?;
                            if had_clip {
                                mats.push([-1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                            }
                            let (rdx, rdy) = recenter_object(&mut obj, 2.0 * ucx - ocx, ocy);
                            if had_clip && (rdx.abs() > 1e-6 || rdy.abs() > 1e-6) {
                                mats.push([1.0, 0.0, 0.0, 1.0, rdx, rdy]);
                            }
                        }
                        ObjectTransform::FlipVertical => {
                            obj.flip_vertically()
                                .map_err(|e| RenderError::Render(format!("Flip V failed: {e}")))?;
                            if had_clip {
                                mats.push([1.0, 0.0, 0.0, -1.0, 0.0, 0.0]);
                            }
                            let (rdx, rdy) = recenter_object(&mut obj, ocx, 2.0 * ucy - ocy);
                            if had_clip && (rdx.abs() > 1e-6 || rdy.abs() > 1e-6) {
                                mats.push([1.0, 0.0, 0.0, 1.0, rdx, rdy]);
                            }
                        }
                        ObjectTransform::SetBounds {
                            x_pt,
                            y_pt,
                            width_pt,
                            height_pt,
                        } => {
                            let sx = (width_pt / uw).max(0.05) as f32;
                            let sy = (height_pt / uh).max(0.05) as f32;
                            if (sx - 1.0).abs() > 1e-3 || (sy - 1.0).abs() > 1e-3 {
                                obj.scale(sx, sy)
                                    .map_err(|e| RenderError::Render(format!("SetBounds scale failed: {e}")))?;
                                if had_clip {
                                    mats.push([sx as f64, 0.0, 0.0, sy as f64, 0.0, 0.0]);
                                }
                            }
                            if let Ok(after) = obj.bounds().map(|q| q.to_rect()) {
                                let target_x = x_pt + (bx - ux) * sx as f64;
                                let target_y = y_pt + (by - uy) * sy as f64;
                                let dx = target_x - after.left().value as f64;
                                let dy = target_y - after.bottom().value as f64;
                                obj.translate(PdfPoints::new(dx as f32), PdfPoints::new(dy as f32))
                                    .map_err(|e| RenderError::Render(format!("SetBounds translate failed: {e}")))?;
                                if had_clip && (dx.abs() > 1e-6 || dy.abs() > 1e-6) {
                                    mats.push([1.0, 0.0, 0.0, 1.0, dx, dy]);
                                }
                            }
                        }
                        ObjectTransform::Delete => unreachable!(),
                    }
                    if had_clip && !mats.is_empty() {
                        clip_ops.push((idx, mats));
                    }
                }
            }

            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
        }

        let bytes = doc
            .save_to_bytes()
            .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))?;
        drop(doc);

        if !clip_ops.is_empty() {
            if let Some(raw_lock) = PDFIUM_RAW.get() {
                if let Ok(raw) = raw_lock.lock() {
                    if let Ok(fixed) =
                        transform_clip_paths_raw(raw.0.as_ref(), &bytes, page_index, &clip_ops)
                    {
                        return Ok(fixed);
                    }
                }
            }
        }
        Ok(bytes)
    }

    /// Update fill color, stroke color, stroke width, draw flags, or font size
    /// across one or more selected objects (supporting vector paths and text).
    pub fn set_objects_style(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        object_indices: &[usize],
        style: &ObjectStyleUpdate,
    ) -> Result<Vec<u8>, RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for style editing".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let mut doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

        let unique: BTreeSet<usize> = object_indices.iter().copied().collect();
        if unique.is_empty() {
            return Err(RenderError::Render("No target objects provided".into()));
        }

        {
            let mut page = doc
                .pages_mut()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;

            for &idx in &unique {
                let mut obj = page
                    .objects_mut()
                    .get(idx as PdfPageObjectIndex)
                    .map_err(|e| RenderError::Render(format!("Object {idx} not found: {e}")))?;

                if let Some([r, g, b, a]) = style.fill_rgba {
                    let _ = obj.set_fill_color(PdfColor::new(r, g, b, a));
                }
                if let Some([r, g, b, a]) = style.stroke_rgba {
                    let _ = obj.set_stroke_color(PdfColor::new(r, g, b, a));
                }
                if let Some(w) = style.stroke_width_pt {
                    let _ = obj.set_stroke_width(PdfPoints::new(w.max(0.0)));
                }

                let fill_en = style.fill_enabled;
                let stroke_en = style.stroke_enabled;
                if let Some(path_obj) = obj.as_path_object_mut() {
                    if fill_en.is_some() || stroke_en.is_some() {
                        let cur_fill = !matches!(
                            path_obj.fill_mode().unwrap_or(PdfPathFillMode::None),
                            PdfPathFillMode::None
                        );
                        let cur_stroke = path_obj.is_stroked().unwrap_or(false);
                        let next_fill = if fill_en.unwrap_or(cur_fill) {
                            PdfPathFillMode::Winding
                        } else {
                            PdfPathFillMode::None
                        };
                        let next_stroke = stroke_en.unwrap_or(cur_stroke);
                        let _ = path_obj.set_fill_and_stroke_mode(next_fill, next_stroke);
                    }
                }

                if let Some(target_font_sz) = style.font_size_pt {
                    if let Some(text_obj) = obj.as_text_object() {
                        let cur_sz = text_obj.scaled_font_size().value;
                        if cur_sz > 0.5 && (target_font_sz - cur_sz).abs() > 0.05 {
                            if let Ok(before) = obj.bounds().map(|q| q.to_rect()) {
                                let bx = before.left().value as f64;
                                let by = before.bottom().value as f64;
                                let factor = (target_font_sz / cur_sz).clamp(0.1, 10.0);
                                let _ = obj.scale(factor, factor);
                                if let Ok(after) = obj.bounds().map(|q| q.to_rect()) {
                                    let dx = bx - after.left().value as f64;
                                    let dy = by - after.bottom().value as f64;
                                    let _ = obj.translate(
                                        PdfPoints::new(dx as f32),
                                        PdfPoints::new(dy as f32),
                                    );
                                }
                            }
                        }
                    }
                }
            }

            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
        }

        doc.save_to_bytes()
            .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))
    }

    /// Add a basic vector shape (rectangle, ellipse, line, arrow) with optional fill/stroke.
    pub fn add_shape_object(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        spec: &ShapeSpec,
    ) -> Result<Vec<u8>, RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for adding shapes".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

        let stroke_col = spec.stroke_rgba.map(|c| PdfColor::new(c[0], c[1], c[2], c[3]));
        let stroke_w = stroke_col.map(|_| PdfPoints::new(spec.stroke_width_pt.max(0.5)));
        let fill_col = spec.fill_rgba.map(|c| PdfColor::new(c[0], c[1], c[2], c[3]));

        {
            let mut page = doc
                .pages()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
            let x0 = spec.x_pt.min(spec.x_pt + spec.width_pt) as f32;
            let y0 = spec.y_pt.min(spec.y_pt + spec.height_pt) as f32;
            let x1 = spec.x_pt.max(spec.x_pt + spec.width_pt) as f32;
            let y1 = spec.y_pt.max(spec.y_pt + spec.height_pt) as f32;
            let rect = PdfRect::new_from_values(y0, x0, y1, x1);

            match spec.kind {
                ShapeKind::Rect => {
                    page.objects_mut()
                        .create_path_object_rect(rect, stroke_col, stroke_w, fill_col)
                        .map_err(|e| RenderError::Render(format!("Create rect failed: {e}")))?;
                }
                ShapeKind::RoundedRect => {
                    let w = (x1 - x0).max(1.0);
                    let h = (y1 - y0).max(1.0);
                    let r = spec.corner_radius_pt.max(6.0).min(w * 0.45).min(h * 0.45);
                    let k = r * 0.552_284_7_f32;
                    let mut path = PdfPagePathObject::new(
                        &doc,
                        PdfPoints::new(x0 + r),
                        PdfPoints::new(y0),
                        stroke_col,
                        stroke_w,
                        fill_col,
                    )
                    .map_err(|e| RenderError::Render(format!("Create rounded rect failed: {e}")))?;
                    let _ = path.line_to(PdfPoints::new(x1 - r), PdfPoints::new(y0));
                    let _ = path.bezier_to(
                        PdfPoints::new(x1),
                        PdfPoints::new(y0 + r),
                        PdfPoints::new(x1 - r + k),
                        PdfPoints::new(y0),
                        PdfPoints::new(x1),
                        PdfPoints::new(y0 + r - k),
                    );
                    let _ = path.line_to(PdfPoints::new(x1), PdfPoints::new(y1 - r));
                    let _ = path.bezier_to(
                        PdfPoints::new(x1 - r),
                        PdfPoints::new(y1),
                        PdfPoints::new(x1),
                        PdfPoints::new(y1 - r + k),
                        PdfPoints::new(x1 - r + k),
                        PdfPoints::new(y1),
                    );
                    let _ = path.line_to(PdfPoints::new(x0 + r), PdfPoints::new(y1));
                    let _ = path.bezier_to(
                        PdfPoints::new(x0),
                        PdfPoints::new(y1 - r),
                        PdfPoints::new(x0 + r - k),
                        PdfPoints::new(y1),
                        PdfPoints::new(x0),
                        PdfPoints::new(y1 - r + k),
                    );
                    let _ = path.line_to(PdfPoints::new(x0), PdfPoints::new(y0 + r));
                    let _ = path.bezier_to(
                        PdfPoints::new(x0 + r),
                        PdfPoints::new(y0),
                        PdfPoints::new(x0),
                        PdfPoints::new(y0 + r - k),
                        PdfPoints::new(x0 + r - k),
                        PdfPoints::new(y0),
                    );
                    let _ = path.close_path();
                    page.objects_mut()
                        .add_path_object(path)
                        .map_err(|e| RenderError::Render(format!("Add rounded rect failed: {e}")))?;
                }
                ShapeKind::Ellipse => {
                    page.objects_mut()
                        .create_path_object_ellipse(rect, stroke_col, stroke_w, fill_col)
                        .map_err(|e| RenderError::Render(format!("Create ellipse failed: {e}")))?;
                }
                ShapeKind::Triangle
                | ShapeKind::Diamond
                | ShapeKind::Pentagon
                | ShapeKind::Hexagon
                | ShapeKind::Star => {
                    let cx = (x0 + x1) * 0.5;
                    let cy = (y0 + y1) * 0.5;
                    let rx = ((x1 - x0) * 0.5).max(1.0);
                    let ry = ((y1 - y0) * 0.5).max(1.0);
                    let pts: Vec<(f32, f32)> = match spec.kind {
                        ShapeKind::Triangle => vec![(cx, y1), (x1, y0), (x0, y0)],
                        ShapeKind::Diamond => vec![(cx, y1), (x1, cy), (cx, y0), (x0, cy)],
                        ShapeKind::Pentagon => (0..5)
                            .map(|i| {
                                let a = std::f32::consts::FRAC_PI_2
                                    + (i as f32) * std::f32::consts::TAU / 5.0;
                                (cx + rx * a.cos(), cy + ry * a.sin())
                            })
                            .collect(),
                        ShapeKind::Hexagon => (0..6)
                            .map(|i| {
                                let a = (i as f32) * std::f32::consts::TAU / 6.0;
                                (cx + rx * a.cos(), cy + ry * a.sin())
                            })
                            .collect(),
                        ShapeKind::Star => (0..10)
                            .map(|i| {
                                let a = std::f32::consts::FRAC_PI_2
                                    + (i as f32) * std::f32::consts::TAU / 10.0;
                                let scale = if i % 2 == 0 { 1.0 } else { 0.42 };
                                (cx + rx * scale * a.cos(), cy + ry * scale * a.sin())
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    if let Some(&(sx, sy)) = pts.first() {
                        let mut path = PdfPagePathObject::new(
                            &doc,
                            PdfPoints::new(sx),
                            PdfPoints::new(sy),
                            stroke_col,
                            stroke_w,
                            fill_col,
                        )
                        .map_err(|e| RenderError::Render(format!("Create polygon failed: {e}")))?;
                        for &(px, py) in &pts[1..] {
                            let _ = path.line_to(PdfPoints::new(px), PdfPoints::new(py));
                        }
                        let _ = path.close_path();
                        page.objects_mut()
                            .add_path_object(path)
                            .map_err(|e| RenderError::Render(format!("Add polygon failed: {e}")))?;
                    }
                }
                ShapeKind::Line | ShapeKind::Arrow | ShapeKind::DoubleArrow => {
                    let sx = spec.x_pt as f32;
                    let sy = spec.y_pt as f32;
                    let ex = (spec.x_pt + spec.width_pt) as f32;
                    let ey = (spec.y_pt + spec.height_pt) as f32;
                    let col = stroke_col.or(fill_col).unwrap_or(PdfColor::BLACK);
                    let sw = stroke_w.unwrap_or_else(|| PdfPoints::new(spec.stroke_width_pt.max(1.5)));
                    let mut path = PdfPagePathObject::new(
                        &doc,
                        PdfPoints::new(sx),
                        PdfPoints::new(sy),
                        Some(col),
                        Some(sw),
                        None,
                    )
                    .map_err(|e| RenderError::Render(format!("Create line failed: {e}")))?;
                    path.line_to(PdfPoints::new(ex), PdfPoints::new(ey))
                        .map_err(|e| RenderError::Render(format!("Line segment failed: {e}")))?;

                    let dx = (ex - sx) as f64;
                    let dy = (ey - sy) as f64;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    let head = (len * 0.22).clamp(8.0, 22.0);
                    let angle = dy.atan2(dx);
                    if matches!(spec.kind, ShapeKind::Arrow | ShapeKind::DoubleArrow) {
                        for delta_ang in [std::f64::consts::PI * 0.82, -std::f64::consts::PI * 0.82] {
                            let ax = ex as f64 + head * (angle + delta_ang).cos();
                            let ay = ey as f64 + head * (angle + delta_ang).sin();
                            let _ = path.move_to(PdfPoints::new(ex), PdfPoints::new(ey));
                            let _ = path.line_to(PdfPoints::new(ax as f32), PdfPoints::new(ay as f32));
                        }
                    }
                    if spec.kind == ShapeKind::DoubleArrow {
                        let rev = angle + std::f64::consts::PI;
                        for delta_ang in [std::f64::consts::PI * 0.82, -std::f64::consts::PI * 0.82] {
                            let ax = sx as f64 + head * (rev + delta_ang).cos();
                            let ay = sy as f64 + head * (rev + delta_ang).sin();
                            let _ = path.move_to(PdfPoints::new(sx), PdfPoints::new(sy));
                            let _ = path.line_to(PdfPoints::new(ax as f32), PdfPoints::new(ay as f32));
                        }
                    }

                    page.objects_mut()
                        .add_path_object(path)
                        .map_err(|e| RenderError::Render(format!("Add shape failed: {e}")))?;
                }
            }

            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
        }

        doc.save_to_bytes()
            .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))
    }

    /// Copy / paste / duplicate objects from any source PDF page (same page, another page,
    /// or another document) onto `target_page` of `target_pdf`, returning updated PDF bytes
    /// and newly inserted object indices.
    #[allow(clippy::too_many_arguments)]
    pub fn paste_objects_from_pdf(
        &self,
        target_pdf: &[u8],
        target_page: usize,
        source_pdf: &[u8],
        source_page: usize,
        source_indices: &[usize],
        dest_x_pt: Option<f64>,
        dest_y_pt: Option<f64>,
    ) -> Result<(Vec<u8>, Vec<usize>), RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for copy/paste".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;

        let src_doc = pdfium
            .load_pdf_from_byte_slice(source_pdf, None)
            .map_err(|e| RenderError::Render(format!("Source PDF load error: {e}")))?;
        let src_pg = src_doc
            .pages()
            .get(source_page as PdfPageIndex)
            .map_err(|e| RenderError::Render(format!("Source page error: {e}")))?;

        enum CapturedObject {
            Text {
                x: f64,
                y: f64,
                text: String,
                font_name: String,
                font_size: f32,
                fill: Option<[u8; 4]>,
                stroke: Option<[u8; 4]>,
            },
            Path {
                segs: Vec<(PdfPathSegmentType, f32, f32, bool)>,
                fill: Option<[u8; 4]>,
                stroke: Option<[u8; 4]>,
                stroke_width: f32,
                fill_mode: PdfPathFillMode,
                is_stroked: bool,
            },
            Image {
                x: f64,
                y: f64,
                w: f64,
                h: f64,
                img: image::DynamicImage,
            },
        }

        let unique: BTreeSet<usize> = source_indices.iter().copied().collect();
        let mut captured: Vec<CapturedObject> = Vec::new();
        let mut ux = f64::MAX;
        let mut uy = f64::MAX;

        for &idx in &unique {
            let Ok(obj) = src_pg.objects().get(idx as PdfPageObjectIndex) else {
                continue;
            };
            let Ok(rect) = obj.bounds().map(|q| q.to_rect()) else {
                continue;
            };
            let bx = rect.left().value as f64;
            let by = rect.bottom().value as f64;
            let bw = (rect.width().value as f64).max(1.0);
            let bh = (rect.height().value as f64).max(1.0);
            ux = ux.min(bx);
            uy = uy.min(by);

            let fill = obj
                .fill_color()
                .ok()
                .map(|c| [c.red(), c.green(), c.blue(), c.alpha()]);
            let stroke = obj
                .stroke_color()
                .ok()
                .map(|c| [c.red(), c.green(), c.blue(), c.alpha()]);

            match &obj {
                PdfPageObject::Text(t) => {
                    captured.push(CapturedObject::Text {
                        x: bx,
                        y: by,
                        text: t.text(),
                        font_name: t.font().name(),
                        font_size: t.scaled_font_size().value.max(4.0),
                        fill,
                        stroke,
                    });
                }
                PdfPageObject::Path(p) => {
                    let mat = obj.matrix().unwrap_or(PdfMatrix::IDENTITY);
                    let mut segs = Vec::new();
                    for seg in p.segments().transform(mat).iter() {
                        segs.push((
                            seg.segment_type(),
                            seg.x().value,
                            seg.y().value,
                            seg.is_close(),
                        ));
                    }
                    if !segs.is_empty() {
                        captured.push(CapturedObject::Path {
                            segs,
                            fill,
                            stroke,
                            stroke_width: obj.stroke_width().map(|w| w.value).unwrap_or(1.0),
                            fill_mode: p.fill_mode().unwrap_or(PdfPathFillMode::None),
                            is_stroked: p.is_stroked().unwrap_or(true),
                        });
                    }
                }
                PdfPageObject::Image(im) => {
                    if let Ok(dyn_img) = im
                        .get_processed_image(&src_doc)
                        .or_else(|_| im.get_raw_image())
                    {
                        captured.push(CapturedObject::Image {
                            x: bx,
                            y: by,
                            w: bw,
                            h: bh,
                            img: dyn_img,
                        });
                    }
                }
                _ => {}
            }
        }

        if captured.is_empty() {
            return Err(RenderError::Render("No copyable objects found in selection".into()));
        }

        let dx = match dest_x_pt {
            Some(tx) => tx - ux,
            None => 16.0,
        };
        let dy = match dest_y_pt {
            Some(ty) => ty - uy,
            None => -16.0,
        };

        let mut dst_doc = pdfium
            .load_pdf_from_byte_slice(target_pdf, None)
            .map_err(|e| RenderError::Render(format!("Target PDF load error: {e}")))?;

        let new_indices = {
            let mut page = dst_doc
                .pages()
                .get(target_page as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Target page error: {e}")))?;
            let start_count = page.objects().len();

            for item in captured {
                match item {
                    CapturedObject::Text {
                        x,
                        y,
                        text,
                        font_name,
                        font_size,
                        fill,
                        stroke,
                    } => {
                        let tok = pick_builtin_pdfium_font(&mut dst_doc, &font_name);
                        if let Ok(mut obj) = page.objects_mut().create_text_object(
                            PdfPoints::new((x + dx) as f32),
                            PdfPoints::new((y + dy) as f32),
                            text,
                            tok,
                            PdfPoints::new(font_size),
                        ) {
                            if let Some([r, g, b, a]) = fill {
                                let _ = obj.set_fill_color(PdfColor::new(r, g, b, a));
                            }
                            if let Some([r, g, b, a]) = stroke {
                                let _ = obj.set_stroke_color(PdfColor::new(r, g, b, a));
                            }
                        }
                    }
                    CapturedObject::Path {
                        segs,
                        fill,
                        stroke,
                        stroke_width,
                        fill_mode,
                        is_stroked,
                    } => {
                        let (_, sx0, sy0, _) = segs[0];
                        let sc = stroke.map(|c| PdfColor::new(c[0], c[1], c[2], c[3]));
                        let sw = if is_stroked {
                            Some(PdfPoints::new(stroke_width.max(0.5)))
                        } else {
                            None
                        };
                        let fc = if !matches!(fill_mode, PdfPathFillMode::None) {
                            fill.map(|c| PdfColor::new(c[0], c[1], c[2], c[3]))
                        } else {
                            None
                        };
                        if let Ok(mut path) = PdfPagePathObject::new(
                            &dst_doc,
                            PdfPoints::new(sx0 + dx as f32),
                            PdfPoints::new(sy0 + dy as f32),
                            sc,
                            sw,
                            fc,
                        ) {
                            let mut i = 1;
                            while i < segs.len() {
                                let (st, px, py, closed) = segs[i];
                                match st {
                                    PdfPathSegmentType::MoveTo => {
                                        let _ = path.move_to(
                                            PdfPoints::new(px + dx as f32),
                                            PdfPoints::new(py + dy as f32),
                                        );
                                    }
                                    PdfPathSegmentType::LineTo => {
                                        let _ = path.line_to(
                                            PdfPoints::new(px + dx as f32),
                                            PdfPoints::new(py + dy as f32),
                                        );
                                    }
                                    PdfPathSegmentType::BezierTo if i + 2 < segs.len() => {
                                        let (_, c2x, c2y, _) = segs[i + 1];
                                        let (_, ex, ey, bez_closed) = segs[i + 2];
                                        let _ = path.bezier_to(
                                            PdfPoints::new(ex + dx as f32),
                                            PdfPoints::new(ey + dy as f32),
                                            PdfPoints::new(px + dx as f32),
                                            PdfPoints::new(py + dy as f32),
                                            PdfPoints::new(c2x + dx as f32),
                                            PdfPoints::new(c2y + dy as f32),
                                        );
                                        if bez_closed {
                                            let _ = path.close_path();
                                        }
                                        i += 3;
                                        continue;
                                    }
                                    _ => {}
                                }
                                if closed {
                                    let _ = path.close_path();
                                }
                                i += 1;
                            }
                            let _ = path.set_fill_and_stroke_mode(fill_mode, is_stroked);
                            let _ = page.objects_mut().add_path_object(path);
                        }
                    }
                    CapturedObject::Image { x, y, w, h, img } => {
                        let _ = page.objects_mut().create_image_object(
                            PdfPoints::new((x + dx) as f32),
                            PdfPoints::new((y + dy) as f32),
                            &img,
                            Some(PdfPoints::new(w as f32)),
                            Some(PdfPoints::new(h as f32)),
                        );
                    }
                }
            }

            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
            let end_count = page.objects().len();
            (start_count..end_count).collect::<Vec<usize>>()
        };

        let bytes = dst_doc
            .save_to_bytes()
            .map_err(|e| RenderError::Render(format!("Target save failed: {e}")))?;
        Ok((bytes, new_indices))
    }

    /// Render a page at arbitrary print DPI with optional ITU-R BT.601 grayscale conversion.
    pub fn render_page_at_dpi(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        dpi: u32,
        grayscale: bool,
    ) -> Result<CachedFrame, RenderError> {
        let zoom = (dpi.clamp(72, 1200) as f32) / 96.0;
        let mut frame = self.render_page_bytes(pdf_bytes, page_index, zoom)?;
        if grayscale {
            for px in frame.rgba.chunks_exact_mut(4) {
                let lum = ((px[0] as u32 * 299 + px[1] as u32 * 587 + px[2] as u32 * 114) / 1000)
                    as u8;
                px[0] = lum;
                px[1] = lum;
                px[2] = lum;
            }
        }
        Ok(frame)
    }

    /// Reorder page objects by Z-order permutation (`0` = bottom/back, `len-1` = top/front).
    pub fn reorder_page_objects(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        new_order: &[usize],
    ) -> Result<Vec<u8>, RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for layer reordering".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let mut doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

        {
            let mut page = doc
                .pages_mut()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
            let count = page.objects().len();
            if new_order.len() != count {
                return Err(RenderError::Render(format!(
                    "Layer order length {} does not match page object count {count}",
                    new_order.len()
                )));
            }
            let saved_paints: Vec<Option<SavedObjPaint>> = page
                .objects()
                .iter()
                .map(|o| snapshot_obj_paint(&o))
                .collect();
            let mut extracted: Vec<Option<(PdfPageObject<'_>, Option<SavedObjPaint>)>> =
                Vec::with_capacity(count);
            for i in 0..count {
                let obj = page
                    .objects_mut()
                    .remove_object_at_index(0)
                    .map_err(|e| RenderError::Render(format!("Layer detach failed: {e}")))?;
                extracted.push(Some((obj, saved_paints.get(i).and_then(|s| s.clone()))));
            }
            for &orig_idx in new_order {
                let (mut obj, paint) = extracted
                    .get_mut(orig_idx)
                    .and_then(|slot| slot.take())
                    .ok_or_else(|| RenderError::Render(format!("Duplicate/invalid layer index {orig_idx}")))?;
                if let Some(p) = paint {
                    restore_obj_paint(&mut obj, &p);
                }
                page.objects_mut()
                    .add_object(obj)
                    .map_err(|e| RenderError::Render(format!("Layer attach failed: {e}")))?;
            }
            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
        }

        doc.save_to_bytes()
            .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))
    }

    pub fn apply_layer_order(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        selected_indices: &[usize],
        op: LayerOrderOp,
    ) -> Result<(Vec<u8>, Vec<usize>), RenderError> {
        let count = {
            let mutex = PDFIUM_INSTANCE
                .get()
                .filter(|_| self.pdfium_available)
                .ok_or_else(|| RenderError::Render("PDFium runtime required for layer reordering".into()))?;
            let pdfium = mutex
                .lock()
                .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
            let doc = pdfium
                .load_pdf_from_byte_slice(pdf_bytes, None)
                .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;
            let page = doc
                .pages()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
            page.objects().len()
        };
        let (perm, updated_sel) = compute_layer_permutation(count, selected_indices, op);
        let bytes = self.reorder_page_objects(pdf_bytes, page_index, &perm)?;
        Ok((bytes, updated_sel))
    }

    /// Export a rendered PDF page into PNG, JPEG, WebP, BMP, TIFF, ICO, or TGA bytes.
    pub fn export_page_as_image_bytes(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        dpi: u32,
        format: PageImageFormat,
    ) -> Result<Vec<u8>, RenderError> {
        let frame = self.render_page_at_dpi(pdf_bytes, page_index, dpi, false)?;
        let rgba_img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)
            .ok_or_else(|| RenderError::Render("Invalid RGBA buffer from page render".into()))?;
        let dyn_img = image::DynamicImage::ImageRgba8(rgba_img);
        let mut out = std::io::Cursor::new(Vec::new());
        match format {
            PageImageFormat::Png => dyn_img.write_to(&mut out, image::ImageFormat::Png),
            PageImageFormat::Jpeg => image::DynamicImage::ImageRgb8(dyn_img.into_rgb8())
                .write_to(&mut out, image::ImageFormat::Jpeg),
            PageImageFormat::WebP => dyn_img.write_to(&mut out, image::ImageFormat::WebP),
            PageImageFormat::Bmp => dyn_img.write_to(&mut out, image::ImageFormat::Bmp),
            PageImageFormat::Tiff => dyn_img.write_to(&mut out, image::ImageFormat::Tiff),
            PageImageFormat::Ico => dyn_img
                .thumbnail(256, 256)
                .write_to(&mut out, image::ImageFormat::Ico),
            PageImageFormat::Tga => dyn_img.write_to(&mut out, image::ImageFormat::Tga),
        }
        .map_err(|e| RenderError::Render(format!("Image encode error ({:?}): {e}", format)))?;
        Ok(out.into_inner())
    }

    pub fn export_page_as_image_file(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        dpi: u32,
        format: PageImageFormat,
        out_path: &std::path::Path,
    ) -> Result<usize, RenderError> {
        let bytes = self.export_page_as_image_bytes(pdf_bytes, page_index, dpi, format)?;
        let len = bytes.len();
        pede_ef_core::atomic_write(out_path, &bytes)?;
        Ok(len)
    }

    /// Change the font of one or more selected text objects to a standard PDF font or an embedded
    /// TrueType font (system font or synthesized OCR glyph font), preserving text, bounds, color, and Z-order.
    pub fn change_text_objects_font(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        object_indices: &[usize],
        font_name: &str,
        custom_ttf_bytes: Option<&[u8]>,
    ) -> Result<Vec<u8>, RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for font switching".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let mut doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

        let unique: BTreeSet<usize> = object_indices.iter().copied().collect();
        if unique.is_empty() {
            return Err(RenderError::Render("No target text objects provided".into()));
        }

        let tok = if let Some(ttf) = custom_ttf_bytes {
            doc.fonts_mut()
                .load_true_type_from_bytes(ttf, false)
                .or_else(|_| doc.fonts_mut().load_true_type_from_bytes(ttf, true))
                .unwrap_or_else(|_| pick_builtin_pdfium_font(&mut doc, font_name))
        } else {
            pick_builtin_pdfium_font(&mut doc, font_name)
        };

        {
            let mut page = doc
                .pages()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
            let count = page.objects().len();

            // Capture text string, font size, colors, and bounds WHILE still attached to `page`
            // (PDFium requires an active text page handle for `FPDFTextObj_GetText`).
            let mut captured: std::collections::BTreeMap<
                usize,
                (String, f32, Option<PdfColor>, Option<PdfColor>, Option<PdfRect>),
            > = std::collections::BTreeMap::new();
            for (idx, obj) in page.objects().iter().enumerate() {
                if !unique.contains(&idx) {
                    continue;
                }
                if let Some(t_obj) = obj.as_text_object() {
                    let text = t_obj.text();
                    if !text.is_empty() {
                        let font_sz = t_obj.scaled_font_size().value.max(4.0);
                        let fill = obj.fill_color().ok();
                        let stroke = obj.stroke_color().ok();
                        let bounds = obj.bounds().ok().map(|q| q.to_rect());
                        captured.insert(idx, (text, font_sz, fill, stroke, bounds));
                    }
                }
            }

            let saved_paints: Vec<Option<SavedObjPaint>> = page
                .objects()
                .iter()
                .map(|o| snapshot_obj_paint(&o))
                .collect();
            let mut drained: Vec<(PdfPageObject<'_>, Option<SavedObjPaint>)> =
                Vec::with_capacity(count);
            for i in 0..count {
                if let Ok(obj) = page.objects_mut().remove_object_at_index(0) {
                    drained.push((obj, saved_paints.get(i).and_then(|s| s.clone())));
                }
            }

            for (idx, (mut obj, paint)) in drained.into_iter().enumerate() {
                if let Some((text, font_sz, fill, stroke, bounds)) = captured.remove(&idx) {
                    let bx = bounds.as_ref().map(|r| r.left().value).unwrap_or(72.0);
                    let by = bounds.as_ref().map(|r| r.bottom().value).unwrap_or(720.0);
                    drop(obj);
                    if let Ok(mut new_t) = page.objects_mut().create_text_object(
                        PdfPoints::new(bx),
                        PdfPoints::new(by),
                        &text,
                        tok,
                        PdfPoints::new(font_sz),
                    ) {
                        if let Some(fc) = fill {
                            let _ = new_t.set_fill_color(fc);
                        }
                        if let Some(sc) = stroke {
                            let _ = new_t.set_stroke_color(sc);
                        }
                        if let Some(orig) = bounds {
                            if let Ok(cur) = new_t.bounds().map(|q| q.to_rect()) {
                                let _ = new_t.translate(
                                    PdfPoints::new(orig.left().value - cur.left().value),
                                    PdfPoints::new(orig.bottom().value - cur.bottom().value),
                                );
                            }
                        }
                    }
                    continue;
                }
                if let Some(p) = paint {
                    restore_obj_paint(&mut obj, &p);
                }
                let _ = page.objects_mut().add_object(obj);
            }
            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
        }

        doc.save_to_bytes()
            .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))
    }

    /// Extract a selected visual image directly by object index in Raw, Transparent PNG, or White-BG PNG mode.
    pub fn extract_visual_image(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        object_index: usize,
        mode: ImageExtractMode,
    ) -> Result<ExtractedVisualImage, RenderError> {
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for visual image extraction".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;
        let page = doc
            .pages()
            .get(page_index as PdfPageIndex)
            .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
        let obj = page
            .objects()
            .get(object_index as PdfPageObjectIndex)
            .map_err(|e| RenderError::Render(format!("Object {object_index} not found: {e}")))?;
        let im = obj
            .as_image_object()
            .ok_or_else(|| RenderError::Render(format!("Object {object_index} is not an image")))?;

        let filters: String = im
            .filters()
            .iter()
            .map(|f| f.name().to_string())
            .collect::<Vec<_>>()
            .join("+");
        let w = im.width().map(|p| p.max(0) as u32).unwrap_or(0);
        let h = im.height().map(|p| p.max(0) as u32).unwrap_or(0);

        if mode == ImageExtractMode::RawOriginal {
            if filters.contains("DCTDecode") {
                if let Ok(raw) = im.get_raw_image_data() {
                    if !raw.is_empty() {
                        return Ok(ExtractedVisualImage {
                            bytes: raw,
                            extension: "jpg",
                            width: w,
                            height: h,
                            has_transparency: false,
                            filters,
                        });
                    }
                }
            }
            if filters.contains("JPXDecode") {
                if let Ok(raw) = im.get_raw_image_data() {
                    if !raw.is_empty() {
                        return Ok(ExtractedVisualImage {
                            bytes: raw,
                            extension: "jp2",
                            width: w,
                            height: h,
                            has_transparency: false,
                            filters,
                        });
                    }
                }
            }
            let raw_img = im
                .get_raw_image()
                .or_else(|_| im.get_processed_image(&doc))
                .map_err(|e| RenderError::Render(format!("Raw image decode failed: {e}")))?;
            let (rw, rh) = (raw_img.width(), raw_img.height());
            let mut out = std::io::Cursor::new(Vec::new());
            raw_img
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(|e| RenderError::Render(format!("PNG encode failed: {e}")))?;
            return Ok(ExtractedVisualImage {
                bytes: out.into_inner(),
                extension: "png",
                width: rw,
                height: rh,
                has_transparency: raw_img.color().has_alpha(),
                filters,
            });
        }

        let proc_img = im
            .get_processed_image(&doc)
            .or_else(|_| im.get_raw_image())
            .map_err(|e| RenderError::Render(format!("Image decode failed: {e}")))?;
        let rgba = proc_img.to_rgba8();
        let (pw, ph) = rgba.dimensions();
        let has_trans = rgba.pixels().any(|p| p.0[3] < 250);

        let mut out = std::io::Cursor::new(Vec::new());
        if mode == ImageExtractMode::ProcessedWhiteBg {
            let mut rgb = image::RgbImage::new(pw, ph);
            for (x, y, p) in rgba.enumerate_pixels() {
                let a = p.0[3] as f32 / 255.0;
                let inv = 1.0 - a;
                rgb.put_pixel(
                    x,
                    y,
                    image::Rgb([
                        (p.0[0] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8,
                        (p.0[1] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8,
                        (p.0[2] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
            image::DynamicImage::ImageRgb8(rgb)
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(|e| RenderError::Render(format!("PNG encode failed: {e}")))?;
        } else {
            image::DynamicImage::ImageRgba8(rgba)
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(|e| RenderError::Render(format!("PNG encode failed: {e}")))?;
        }

        Ok(ExtractedVisualImage {
            bytes: out.into_inner(),
            extension: "png",
            width: pw,
            height: ph,
            has_transparency: has_trans && mode != ImageExtractMode::ProcessedWhiteBg,
            filters,
        })
    }

    /// Render a PDF page region `[x_pt, y_pt, width_pt, height_pt]` into an image (used for QR/barcode & region OCR).
    pub fn render_region_image(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        crop_pt: [f64; 4],
        dpi: u32,
    ) -> Result<image::DynamicImage, RenderError> {
        let frame = self.render_page_at_dpi(pdf_bytes, page_index, dpi.clamp(96, 400), false)?;
        let loaded_doc = Document::load_mem(pdf_bytes).map_err(pede_ef_core::CoreError::from)?;
        let pid = pede_ef_core::ops::page_id_at(&loaded_doc, page_index)?;
        let [mx0, my0, mx1, my1] = pede_ef_core::ops::page_media_box(&loaded_doc, pid);
        let page_w_pt = (mx1 - mx0).abs().max(1.0);
        let page_h_pt = (my1 - my0).abs().max(1.0);
        let [cx, cy, cw, ch] = crop_pt;
        let fw = frame.width as f64;
        let fh = frame.height as f64;
        let pad_pt = 4.0;
        let px0 = ((((cx - pad_pt) - mx0.min(mx1)) / page_w_pt) * fw)
            .floor()
            .clamp(0.0, fw - 2.0) as u32;
        let px1 = ((((cx + cw + pad_pt) - mx0.min(mx1)) / page_w_pt) * fw)
            .ceil()
            .clamp((px0 + 1) as f64, fw) as u32;
        let py0 = ((1.0 - ((cy + ch + pad_pt) - my0.min(my1)) / page_h_pt) * fh)
            .floor()
            .clamp(0.0, fh - 2.0) as u32;
        let py1 = ((1.0 - ((cy - pad_pt) - my0.min(my1)) / page_h_pt) * fh)
            .ceil()
            .clamp((py0 + 1) as f64, fh) as u32;
        let full = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)
            .ok_or_else(|| RenderError::Render("Invalid RGBA frame".into()))?;
        Ok(image::DynamicImage::ImageRgba8(full).crop_imm(
            px0,
            py0,
            (px1 - px0).max(2),
            (py1 - py0).max(2),
        ))
    }

    pub fn scan_region_codes(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        crop_pt: [f64; 4],
        dpi: u32,
    ) -> Result<Vec<pede_ef_core::ops::codes::DecodedCode>, RenderError> {
        let im = self.render_region_image(pdf_bytes, page_index, crop_pt, dpi)?;
        Ok(pede_ef_core::ops::codes::scan_codes_in_image(&im))
    }

    /// Replace an existing image object in place with a new image while preserving its exact bounding box.
    pub fn replace_image_object(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        object_index: usize,
        replacement_bytes: &[u8],
    ) -> Result<Vec<u8>, RenderError> {
        let replacement = image::load_from_memory(replacement_bytes)
            .map_err(|e| RenderError::Render(format!("Invalid replacement image: {e}")))?;
        let mutex = PDFIUM_INSTANCE
            .get()
            .filter(|_| self.pdfium_available)
            .ok_or_else(|| RenderError::Render("PDFium runtime required for image replacement".into()))?;
        let pdfium = mutex
            .lock()
            .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
        let doc = pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

        {
            let mut page = doc
                .pages()
                .get(page_index as PdfPageIndex)
                .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
            let mut obj = page
                .objects_mut()
                .get(object_index as PdfPageObjectIndex)
                .map_err(|e| RenderError::Render(format!("Object {object_index} not found: {e}")))?;
            let im = obj
                .as_image_object_mut()
                .ok_or_else(|| RenderError::Render(format!("Object {object_index} is not an image")))?;
            im.set_image(&replacement)
                .map_err(|e| RenderError::Render(format!("Replace image failed: {e}")))?;
            page.regenerate_content()
                .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
        }
        doc.save_to_bytes()
            .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))
    }
}

fn fnv1a_sample_hash(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let len_bytes = (data.len() as u64).to_le_bytes();
    for b in len_bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let head = &data[..data.len().min(512)];
    for &b in head {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    if data.len() > 512 {
        let tail = &data[data.len().saturating_sub(512)..];
        for &b in tail {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

impl Default for HybridRenderer {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
struct SavedObjPaint {
    is_path: bool,
    fill_color: Option<PdfColor>,
    stroke_color: Option<PdfColor>,
    stroke_width: Option<PdfPoints>,
    fill_mode: Option<PdfPathFillMode>,
    is_stroked: Option<bool>,
}

fn snapshot_obj_paint(obj: &PdfPageObject<'_>) -> Option<SavedObjPaint> {
    match obj {
        PdfPageObject::Text(t) => {
            let mode = t.render_mode();
            let wants_fill = matches!(
                mode,
                PdfPageTextRenderMode::FilledUnstroked
                    | PdfPageTextRenderMode::FilledThenStroked
                    | PdfPageTextRenderMode::FilledUnstrokedClipping
                    | PdfPageTextRenderMode::FilledThenStrokedClipping
            );
            let wants_stroke = matches!(
                mode,
                PdfPageTextRenderMode::StrokedUnfilled
                    | PdfPageTextRenderMode::FilledThenStroked
                    | PdfPageTextRenderMode::StrokedUnfilledClipping
                    | PdfPageTextRenderMode::FilledThenStrokedClipping
            );
            Some(SavedObjPaint {
                is_path: false,
                fill_color: if wants_fill { obj.fill_color().ok() } else { None },
                stroke_color: if wants_stroke { obj.stroke_color().ok() } else { None },
                stroke_width: if wants_stroke { obj.stroke_width().ok() } else { None },
                fill_mode: None,
                is_stroked: None,
            })
        }
        PdfPageObject::Path(p) => {
            let fill_mode = p.fill_mode().ok();
            let is_stroked = p.is_stroked().ok();
            let has_fill = fill_mode.is_some_and(|m| !matches!(m, PdfPathFillMode::None));
            Some(SavedObjPaint {
                is_path: true,
                fill_color: if has_fill { obj.fill_color().ok() } else { None },
                stroke_color: if is_stroked == Some(true) {
                    obj.stroke_color().ok()
                } else {
                    None
                },
                stroke_width: if is_stroked == Some(true) {
                    obj.stroke_width().ok()
                } else {
                    None
                },
                fill_mode,
                is_stroked,
            })
        }
        _ => None,
    }
}

fn restore_obj_paint(obj: &mut PdfPageObject<'_>, p: &SavedObjPaint) {
    if p.is_path {
        if let Some(path) = obj.as_path_object_mut() {
            if let (Some(fm), Some(st)) = (p.fill_mode, p.is_stroked) {
                let _ = path.set_fill_and_stroke_mode(fm, st);
            }
        }
    }
    if let Some(fc) = p.fill_color {
        let _ = obj.set_fill_color(fc);
    }
    if let Some(sc) = p.stroke_color {
        let _ = obj.set_stroke_color(sc);
    }
    if let Some(sw) = p.stroke_width {
        let _ = obj.set_stroke_width(sw);
    }
}

fn transform_clip_paths_raw(
    raw: &dyn PdfiumLibraryBindings,
    pdf_bytes: &[u8],
    page_index: usize,
    ops: &[(usize, Vec<[f64; 6]>)],
) -> Result<Vec<u8>, RenderError> {
    use std::os::raw::{c_int, c_ulong, c_void};

    #[repr(C)]
    struct VecFileWrite {
        inner: FPDF_FILEWRITE,
        buf: Vec<u8>,
    }

    unsafe extern "C" fn write_block(
        p_this: *mut FPDF_FILEWRITE,
        p_data: *const c_void,
        size: c_ulong,
    ) -> c_int {
        if p_this.is_null() || p_data.is_null() {
            return 0;
        }
        unsafe {
            let state = &mut *(p_this as *mut VecFileWrite);
            let slice = std::slice::from_raw_parts(p_data as *const u8, size as usize);
            state.buf.extend_from_slice(slice);
        }
        1
    }

    unsafe {
        let doc = raw.FPDF_LoadMemDocument(pdf_bytes, None);
        if doc.is_null() {
            return Err(RenderError::Render("Raw PDFium load failed".into()));
        }
        let page = raw.FPDF_LoadPage(doc, page_index as c_int);
        if page.is_null() {
            raw.FPDF_CloseDocument(doc);
            return Err(RenderError::Render("Raw PDFium page load failed".into()));
        }
        let mut any_transformed = false;
        for (idx, mats) in ops {
            let obj = raw.FPDFPage_GetObject(page, *idx as c_int);
            if obj.is_null() {
                continue;
            }
            if raw.FPDFPageObj_GetClipPath(obj).is_null() {
                continue;
            }
            for &[a, b, c, d, e, f] in mats {
                raw.FPDFPageObj_TransformClipPath(obj, a, b, c, d, e, f);
                any_transformed = true;
            }
        }
        if !any_transformed {
            raw.FPDF_ClosePage(page);
            raw.FPDF_CloseDocument(doc);
            return Ok(pdf_bytes.to_vec());
        }
        let _ = raw.FPDFPage_GenerateContent(page);
        let mut writer = VecFileWrite {
            inner: FPDF_FILEWRITE {
                version: 1,
                WriteBlock: Some(write_block),
            },
            buf: Vec::with_capacity(pdf_bytes.len()),
        };
        let ok = raw.FPDF_SaveAsCopy(
            doc,
            (&mut writer.inner) as *mut FPDF_FILEWRITE,
            0 as FPDF_DWORD,
        );
        raw.FPDF_ClosePage(page);
        raw.FPDF_CloseDocument(doc);
        if raw.is_true(ok) {
            Ok(writer.buf)
        } else {
            Err(RenderError::Render("Raw PDFium clip-path save failed".into()))
        }
    }
}

fn recenter_object(obj: &mut PdfPageObject<'_>, target_cx: f64, target_cy: f64) -> (f64, f64) {
    if let Ok(after) = obj.bounds().map(|q| q.to_rect()) {
        let acx = after.left().value as f64 + after.width().value as f64 * 0.5;
        let acy = after.bottom().value as f64 + after.height().value as f64 * 0.5;
        let dx = target_cx - acx;
        let dy = target_cy - acy;
        let _ = obj.translate(PdfPoints::new(dx as f32), PdfPoints::new(dy as f32));
        return (dx, dy);
    }
    (0.0, 0.0)
}

fn candidate_pdfium_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(env_path) = std::env::var("PEDE_EF_PDFIUM_PATH") {
        paths.push(PathBuf::from(env_path));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("pdfium.dll"));
            paths.push(dir.join("vendor").join("pdfium").join("pdfium.dll"));
            // Handle running tests inside target/debug/deps/
            if let Some(p2) = dir.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
                paths.push(p2.join("vendor").join("pdfium").join("pdfium.dll"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        paths.push(cwd.join("pdfium.dll"));
        paths.push(cwd.join("vendor").join("pdfium").join("pdfium.dll"));
        if let Some(p1) = cwd.parent() {
            paths.push(p1.join("vendor").join("pdfium").join("pdfium.dll"));
            if let Some(p2) = p1.parent() {
                paths.push(p2.join("vendor").join("pdfium").join("pdfium.dll"));
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_thumbnail_bytes_preserves_landscape_aspect_ratio() {
        let mut doc = lopdf::Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let mut page = lopdf::Dictionary::new();
        page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        page.set("Parent", lopdf::Object::Reference(pages_id));
        page.set(
            "MediaBox",
            lopdf::Object::Array(vec![0.into(), 0.into(), 800.into(), 200.into()]),
        );
        let pid = doc.add_object(lopdf::Object::Dictionary(page));
        let mut pages = lopdf::Dictionary::new();
        pages.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
        pages.set("Kids", lopdf::Object::Array(vec![lopdf::Object::Reference(pid)]));
        pages.set("Count", lopdf::Object::Integer(1));
        doc.objects.insert(pages_id, lopdf::Object::Dictionary(pages));
        let mut cat = lopdf::Dictionary::new();
        cat.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
        cat.set("Pages", lopdf::Object::Reference(pages_id));
        let cat_id = doc.add_object(lopdf::Object::Dictionary(cat));
        doc.trailer.set("Root", lopdf::Object::Reference(cat_id));

        let mut pdf_bytes = Vec::new();
        doc.save_to(&mut pdf_bytes).unwrap();

        let renderer = HybridRenderer::new();
        let thumb = renderer
            .render_thumbnail_bytes(&pdf_bytes, 0, 200)
            .expect("thumbnail should render");
        assert!(
            thumb.width > thumb.height * 2,
            "expected landscape aspect preserved (got {}x{})",
            thumb.width,
            thumb.height
        );
    }
}
