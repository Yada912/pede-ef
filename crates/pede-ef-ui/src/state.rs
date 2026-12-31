use crate::layout::{LayoutAction, PanelOpenTarget, ToolbarEdge, WorkspaceLayout};
use crate::presentation::{PresentationBackdrop, PresentationState, SlideTransition};
use crate::print::PrintDialogState;
use crate::shortcuts::ShortcutRegistry;
use crate::theme::ThemeManager;
use eframe::egui;
use pede_ef_core::ops::codes::{CodeGenOptions, DecodedCode};
use pede_ef_core::ops::export::{save_document_to_bytes, ExportMode};
use pede_ef_core::ops::fonts::PdfFontInfo;
use pede_ef_core::ops::formulas::{
    extract_formulas_from_spans, ExtractedFormula, FormulaFormat, FormulaSpan,
};
use pede_ef_core::ops::fs_props::{
    format_unix_local, read_os_file_properties, OsFileProperties,
};
use pede_ef_core::ops::images::{add_image_to_page, extract_image_rgba, ImagePlacement, PdfImageInfo};
use pede_ef_core::ops::links::PdfLinkInfo;
use pede_ef_core::ops::metadata::{
    detect_pdf_eof_revisions, read_catalog_attributes, read_metadata, PdfCatalogAttributes,
    PdfMetadata, PdfRevisionVersion,
};
use pede_ef_core::ops::pages::{PaperSize, ResizeMode};
use pede_ef_core::ops::sign::{
    list_digital_signatures, read_catalog_signature_perms, CatalogSignaturePerms,
    DigitalSignatureInfo,
};
use pede_ef_core::ops::svg::{add_svg_to_page, SvgPlacement};
use pede_ef_core::ops::tables::{
    extract_table_rules_from_vectors, extract_tables_from_runs_and_rules, ExtractedTable,
    TableCellSpan, TableDetectionMode, TableRuleSegment,
};
use pede_ef_core::ops::text::{add_text_box, list_page_text_runs, TextAlign, TextBoxSpec, TextRunInfo};
use pede_ef_core::ops::vectors::{export_vector_to_svg, list_page_vectors, PdfVectorObject};
use pede_ef_core::ops::watermark::WatermarkAnchor;
use pede_ef_core::{atomic_write, EditHistory, PdfDocumentHandle, SafeProject};
use pede_ef_plugin_api::{discover_mods, LoadedMod, PanelId};
use pede_ef_render::{
    available_ocr_languages, AlignEdge, BoxOcrResult, HybridRenderer, OcrAtlasFieldMeta, OcrMode,
    OcrOptions, PageVisualLayout, RenderCache, RenderWorker, ScannedGlyphAtlas, ShapeKind,
    VisualObjectKind, VisualPageObject,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTool {
    Select,
    Pan,
    EditText,
    AddTextBox,
    AddShape,
    PlaceImage,
    SelectVector,
    EditLink,
    Sign,
    Measure,
    BoxOcr,
    BoxCodeScan,
    BoxTableExtract,
    BoxFormulaExtract,
}

impl ActiveTool {
    pub fn label(self) -> &'static str {
        match self {
            ActiveTool::Select => "Select",
            ActiveTool::Pan => "Pan",
            ActiveTool::EditText => "Edit Text",
            ActiveTool::AddTextBox => "Text Box",
            ActiveTool::AddShape => "Shape",
            ActiveTool::PlaceImage => "Image",
            ActiveTool::SelectVector => "Vector SVG",
            ActiveTool::EditLink => "Hyperlink",
            ActiveTool::Sign => "Sign",
            ActiveTool::Measure => "Measure",
            ActiveTool::BoxOcr => "Box OCR",
            ActiveTool::BoxCodeScan => "Box QR/Barcode",
            ActiveTool::BoxTableExtract => "Box Table",
            ActiveTool::BoxFormulaExtract => "Box Formula",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RulerUnit {
    Mm,
    Cm,
    In,
    Pt,
    Px,
}

impl RulerUnit {
    pub const ALL: [Self; 5] = [Self::Mm, Self::Cm, Self::In, Self::Pt, Self::Px];

    pub fn label(self) -> &'static str {
        match self {
            RulerUnit::Mm => "mm",
            RulerUnit::Cm => "cm",
            RulerUnit::In => "in",
            RulerUnit::Pt => "pt",
            RulerUnit::Px => "px",
        }
    }

    pub fn pt_per_unit(self) -> f64 {
        match self {
            RulerUnit::Mm => 72.0 / 25.4,
            RulerUnit::Cm => 72.0 / 2.54,
            RulerUnit::In => 72.0,
            RulerUnit::Pt => 1.0,
            RulerUnit::Px => 72.0 / 96.0,
        }
    }

    pub fn from_pt(self, pt: f64) -> f64 {
        pt / self.pt_per_unit()
    }

    pub fn format_val(self, pt: f64) -> String {
        let v = self.from_pt(pt);
        match self {
            RulerUnit::Mm => format!("{v:.1} mm"),
            RulerUnit::Cm => format!("{v:.2} cm"),
            RulerUnit::In => format!("{v:.2} in"),
            RulerUnit::Pt => format!("{v:.1} pt"),
            RulerUnit::Px => format!("{v:.1} px"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureEndpoint {
    Start,
    End,
    Both,
}

#[derive(Debug, Clone)]
pub struct MeasureSegment {
    pub id: u64,
    pub page_index: usize,
    pub label: String,
    pub start_pt: (f64, f64),
    pub end_pt: (f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridTileOrder {
    RowMajor,
    ColMajor,
}

#[derive(Debug, Clone)]
pub struct GeneratedVectorFont {
    pub id: u64,
    pub name: String,
    pub ttf_bytes: Vec<u8>,
    pub chars: Vec<char>,
    pub source_page: usize,
    pub from_vectors: bool,
}

#[derive(Debug, Clone)]
pub struct AtlasTextField {
    pub page_index: usize,
    pub image_object_index: Option<usize>,
    pub rect_pt: [f64; 4],
    pub atlas_id: u64,
    pub text: String,
    pub font_size_pt: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewedFontRef {
    Document(usize),
    GeneratedVector(u64),
    ScannedAtlas(u64),
    System { family: String, style_idx: usize },
}

fn default_true() -> bool {
    true
}

pub fn default_panel_open_targets() -> BTreeMap<PanelId, PanelOpenTarget> {
    let mut m = BTreeMap::new();
    m.insert(PanelId::Find, PanelOpenTarget::PopOutWindow);
    m.insert(PanelId::Codes, PanelOpenTarget::PopOutWindow);
    m.insert(PanelId::Scanner, PanelOpenTarget::PopOutWindow);
    m
}

pub struct StagedScanPage {
    pub id: u64,
    pub raw: image::RgbaImage,
    pub options: pede_ef_core::ops::scan::ScanProcessOptions,
    pub preview_tex: Option<egui::TextureHandle>,
    pub thumb_tex: Option<egui::TextureHandle>,
    pub preview_dirty: bool,
    pub label: String,
}

pub struct ScannerPanelState {
    pub devices: Vec<crate::webcam::WebcamDevice>,
    pub devices_scanned: bool,
    pub selected_device: usize,
    pub resolution: crate::webcam::WebcamResolutionPreset,
    pub session: Option<crate::webcam::WebcamSession>,
    pub last_frame_seq: u64,
    pub latest_raw_frame: Option<image::RgbaImage>,
    pub recent_live_frames: std::collections::VecDeque<image::RgbaImage>,
    pub multi_frame_denoise: bool,
    pub live_tex: Option<egui::TextureHandle>,
    pub live_preview_tex: Option<egui::TextureHandle>,
    pub live_options: pede_ef_core::ops::scan::ScanProcessOptions,
    pub show_grid: bool,
    pub show_position_guide: bool,
    pub guide_landscape: bool,
    pub auto_quad_locked: bool,
    pub auto_track_quad: bool,
    pub manual_quad_override: bool,
    pub preview_enhanced_live: bool,
    pub auto_capture: bool,
    pub prev_motion_luma: Vec<u8>,
    pub steady_since: Option<std::time::Instant>,
    pub last_auto_capture: Option<std::time::Instant>,
    pub steady_progress: f32,
    pub detect_frame_counter: u32,
    pub staged_pages: Vec<StagedScanPage>,
    pub selected_staged_idx: Option<usize>,
    pub next_page_id: u64,
    pub insert_target: u8,
    pub run_ocr_after_insert: bool,
    pub status_error: Option<String>,
    pub status_info: Option<String>,
}

impl Default for ScannerPanelState {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            devices_scanned: false,
            selected_device: 0,
            resolution: crate::webcam::WebcamResolutionPreset::FullHd1080,
            session: None,
            last_frame_seq: 0,
            latest_raw_frame: None,
            recent_live_frames: std::collections::VecDeque::with_capacity(6),
            multi_frame_denoise: false,
            live_tex: None,
            live_preview_tex: None,
            live_options: pede_ef_core::ops::scan::ScanProcessOptions::default(),
            show_grid: true,
            show_position_guide: true,
            guide_landscape: false,
            auto_quad_locked: false,
            auto_track_quad: true,
            manual_quad_override: false,
            preview_enhanced_live: false,
            auto_capture: false,
            prev_motion_luma: Vec::new(),
            steady_since: None,
            last_auto_capture: None,
            steady_progress: 0.0,
            detect_frame_counter: 0,
            staged_pages: Vec::new(),
            selected_staged_idx: None,
            next_page_id: 1,
            insert_target: 0,
            run_ocr_after_insert: false,
            status_error: None,
            status_info: None,
        }
    }
}

impl ScannerPanelState {
    pub fn is_streaming(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.is_running())
    }

    pub fn stop_camera(&mut self) {
        if let Some(mut s) = self.session.take() {
            s.stop();
        }
        self.recent_live_frames.clear();
        self.auto_quad_locked = false;
        self.steady_since = None;
        self.steady_progress = 0.0;
    }

    pub fn refresh_devices(&mut self) {
        self.devices_scanned = true;
        match crate::webcam::list_webcams() {
            Ok(list) => {
                self.devices = list;
                if self.selected_device >= self.devices.len() {
                    self.selected_device = 0;
                }
                self.status_error = None;
            }
            Err(e) => {
                self.devices.clear();
                self.selected_device = 0;
                self.status_error = Some(e);
            }
        }
    }

    pub fn capture_image(
        &mut self,
        img: image::RgbaImage,
        opts: pede_ef_core::ops::scan::ScanProcessOptions,
        label: String,
    ) {
        let id = self.next_page_id;
        self.next_page_id += 1;
        self.staged_pages.push(StagedScanPage {
            id,
            raw: img,
            options: opts,
            preview_tex: None,
            thumb_tex: None,
            preview_dirty: true,
            label,
        });
    }
}

#[derive(Clone)]
pub struct CodesPanelState {
    pub active_tab: u8,
    pub decoded: Vec<DecodedCode>,
    pub source_label: String,
    pub source_rect: Option<[f64; 4]>,
    pub gen_opts: CodeGenOptions,
    pub payload_preset: usize,
    pub wifi_ssid: String,
    pub wifi_pass: String,
    pub wifi_auth: String,
    pub wifi_hidden: bool,
    pub vcard_name: String,
    pub vcard_org: String,
    pub vcard_phone: String,
    pub vcard_email: String,
    pub vcard_url: String,
    pub email_to: String,
    pub email_subject: String,
    pub email_body: String,
    pub sms_phone: String,
    pub sms_msg: String,
    pub geo_lat: String,
    pub geo_lon: String,
    pub preview_tex: Option<egui::TextureHandle>,
    pub preview_png: Vec<u8>,
    pub preview_svg: String,
    pub preview_dirty: bool,
    pub gen_error: Option<String>,
}

impl Default for CodesPanelState {
    fn default() -> Self {
        Self {
            active_tab: 0,
            decoded: Vec::new(),
            source_label: String::new(),
            source_rect: None,
            gen_opts: CodeGenOptions::default(),
            payload_preset: 0,
            wifi_ssid: "MyNetwork".into(),
            wifi_pass: String::new(),
            wifi_auth: "WPA".into(),
            wifi_hidden: false,
            vcard_name: "Jane Doe".into(),
            vcard_org: "Organization".into(),
            vcard_phone: "+1-555-0100".into(),
            vcard_email: "jane@example.com".into(),
            vcard_url: "https://example.com".into(),
            email_to: "hello@example.com".into(),
            email_subject: String::new(),
            email_body: String::new(),
            sms_phone: "+1-555-0100".into(),
            sms_msg: "Hello".into(),
            geo_lat: "37.4220".into(),
            geo_lon: "-122.0841".into(),
            preview_tex: None,
            preview_png: Vec::new(),
            preview_svg: String::new(),
            preview_dirty: true,
            gen_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DisplayPrefs {
    show_rulers: bool,
    ruler_unit: RulerUnit,
    monitor_physical_ppi: f32,
    #[serde(default = "default_true")]
    show_guide_on_startup: bool,
    #[serde(default = "default_panel_open_targets")]
    panel_open_targets: BTreeMap<PanelId, PanelOpenTarget>,
    #[serde(default)]
    disabled_mods: BTreeSet<String>,
    #[serde(default)]
    start_fullscreen: bool,
    #[serde(default)]
    auto_present_on_open: bool,
    #[serde(default)]
    presentation_backdrop: PresentationBackdrop,
    #[serde(default)]
    presentation_transition: SlideTransition,
}

pub fn read_saved_start_fullscreen() -> bool {
    let prefs_path = crate::theme::portable_root().join("display_prefs.json");
    std::fs::read_to_string(&prefs_path)
        .ok()
        .and_then(|s| serde_json::from_str::<DisplayPrefs>(&s).ok())
        .is_some_and(|p| p.start_fullscreen)
}

#[cfg(target_os = "windows")]
pub fn detect_monitor_physical_ppi() -> Option<f32> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn ReleaseDC(hwnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetDeviceCaps(hdc: *mut std::ffi::c_void, index: i32) -> i32;
    }
    const HORZSIZE: i32 = 4;
    const HORZRES: i32 = 8;
    const DESKTOPHORZRES: i32 = 118;
    unsafe {
        let hdc = GetDC(std::ptr::null_mut());
        if hdc.is_null() {
            return None;
        }
        let w_mm = GetDeviceCaps(hdc, HORZSIZE);
        let desktop_px = GetDeviceCaps(hdc, DESKTOPHORZRES);
        let logical_px = GetDeviceCaps(hdc, HORZRES);
        ReleaseDC(std::ptr::null_mut(), hdc);
        let px = if desktop_px > 0 { desktop_px } else { logical_px };
        if w_mm > 10 && px > 100 {
            let ppi = (px as f32) / (w_mm as f32 / 25.4);
            if (48.0..=500.0).contains(&ppi) {
                return Some(ppi);
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
pub fn detect_monitor_physical_ppi() -> Option<f32> {
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperUnit {
    Mm,
    Pt,
    Cm,
    In,
}

impl PaperUnit {
    pub const ALL: [Self; 4] = [Self::Mm, Self::Pt, Self::Cm, Self::In];

    pub fn label(self) -> &'static str {
        match self {
            PaperUnit::Mm => "mm",
            PaperUnit::Pt => "pt",
            PaperUnit::Cm => "cm",
            PaperUnit::In => "in",
        }
    }

    pub fn to_pt(self, val: f64) -> f64 {
        match self {
            PaperUnit::Pt => val,
            PaperUnit::Mm => val * 72.0 / 25.4,
            PaperUnit::Cm => val * 72.0 / 2.54,
            PaperUnit::In => val * 72.0,
        }
    }

    pub fn from_pt(self, pt: f64) -> f64 {
        match self {
            PaperUnit::Pt => pt,
            PaperUnit::Mm => pt * 25.4 / 72.0,
            PaperUnit::Cm => pt * 2.54 / 72.0,
            PaperUnit::In => pt / 72.0,
        }
    }
}

pub struct OcrAsyncResult {
    pub pages: Vec<usize>,
    pub mode: OcrMode,
    pub updated_bytes: Option<Vec<u8>>,
    pub block_count: usize,
    pub lang_used: String,
    pub summary: String,
    pub error: Option<String>,
    pub suggested_fonts: Vec<String>,
    pub generated_font_ttf: Option<Vec<u8>>,
    pub generated_font_chars: Vec<char>,
    pub generated_atlas: Option<ScannedGlyphAtlas>,
    pub atlas_fields: Vec<OcrAtlasFieldMeta>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageLayoutMode {
    Single,
    Vertical,
    Horizontal,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiViewSplit {
    Single,
    SideBySide,
    TopBottom,
    Quad,
}

#[derive(Debug, Clone)]
pub struct DocumentViewPane {
    pub page_index: usize,
    pub zoom: f32,
    pub pan_offset: egui::Vec2,
    pub layout_mode: PageLayoutMode,
    pub grid_cols: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindTargetKind {
    All,
    Text,
    Image,
    Vector,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindMatchMode {
    Content,
    FontName,
    FontSize,
    Color,
    ObjectName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindPageScope {
    CurrentPage,
    AllPages,
    CustomRange,
}

#[derive(Debug, Clone)]
pub struct FindMatch {
    pub page_index: usize,
    pub object_index: usize,
    pub kind: VisualObjectKind,
    pub label: String,
    pub detail: String,
    pub bounds_pt: [f64; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    Box,
    Lasso,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectSimilarMode {
    SameImage,
    SameTextContent,
    SameTextFormatting,
    SameColor,
}

#[derive(Debug, Clone)]
pub struct CopiedTextStyle {
    pub font_name: String,
    pub font_size_pt: f32,
    pub fill_rgba: Option<[u8; 4]>,
}

#[derive(Debug, Clone)]
pub enum ClipboardItemKind {
    PdfObjects {
        source_pdf: Arc<Vec<u8>>,
        source_page: usize,
        object_indices: Vec<usize>,
        orig_x_pt: f64,
        orig_y_pt: f64,
        width_pt: f64,
        height_pt: f64,
        preview_text: Option<String>,
    },
    ExternalImage {
        bytes: Arc<Vec<u8>>,
        width_px: u32,
        height_px: u32,
    },
    ExternalText {
        text: String,
    },
}

#[derive(Debug, Clone)]
pub struct ClipboardItem {
    pub id: u64,
    pub label: String,
    pub kind: ClipboardItemKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeEntrySource {
    OpenTab(u64),
    PdfFile(String),
    ImageFile(String),
}

#[derive(Debug, Clone)]
pub struct MergeEntry {
    pub source: MergeEntrySource,
    pub display_name: String,
    pub pages_spec: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformHandleKind {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Rotate,
}

#[derive(Debug, Clone)]
pub struct HandleDragState {
    pub kind: TransformHandleKind,
    pub start_pdf: (f64, f64),
    pub curr_pdf: (f64, f64),
    /// Initial union bbox [x, y, w, h] in PDF points
    pub orig_bounds: [f64; 4],
}

pub struct DocumentTabSnapshot {
    pub handle: Option<PdfDocumentHandle>,
    pub project: Option<SafeProject>,
    pub history: EditHistory,
    pub cached_pdf_bytes: Option<Arc<Vec<u8>>>,
    pub active_page: usize,
    pub selected_pages: BTreeSet<usize>,
    pub zoom: f32,
    pub pan_offset: egui::Vec2,
    pub is_dirty: bool,
    pub lopdf_dirty_from_bytes: bool,
    pub page_revisions: HashMap<usize, u64>,
    pub disk_file_size_bytes: Option<u64>,
    pub ocr_last_summary: Option<String>,
}

pub struct TabSlot {
    pub id: u64,
    pub title: String,
    /// `None` when this slot is the active tab (live state is stored directly on `AppState`).
    pub snapshot: Option<DocumentTabSnapshot>,
}

pub struct AppState {
    pub tabs: Vec<TabSlot>,
    pub active_tab_idx: usize,
    pub next_tab_id: u64,
    pub renaming_tab_id: Option<u64>,
    pub rename_tab_buffer: String,
    pub dragging_tab_id: Option<u64>,

    pub handle: Option<PdfDocumentHandle>,
    pub project: Option<SafeProject>,
    pub history: EditHistory,
    pub doc_revision: u64,
    pub cached_pdf_bytes: Option<Arc<Vec<u8>>>,
    pub is_dirty: bool,
    pub lopdf_dirty_from_bytes: bool,
    pub core_inspection_dirty: bool,
    pub fonts_dirty: bool,
    pub show_save_modal: bool,
    pub save_mode_choice: ExportMode,

    pub active_page: usize,
    pub selected_pages: BTreeSet<usize>,
    pub zoom: f32,
    pub pan_offset: egui::Vec2,
    pub active_tool: ActiveTool,
    pub select_mode: SelectMode,

    // Rulers, distance measurement & 1:1 physical screen calibration
    pub show_rulers: bool,
    pub ruler_unit: RulerUnit,
    pub monitor_physical_ppi: f32,
    pub monitor_ppi_detected: Option<f32>,
    pub measure_anchor_pt: Option<(f64, f64)>,
    pub measure_current_pt: Option<(f64, f64)>,
    pub measure_segments: Vec<MeasureSegment>,
    pub next_measure_id: u64,
    pub selected_measure_id: Option<u64>,
    pub measure_align_endpoint: MeasureEndpoint,
    pub show_calibrate_modal: bool,

    // Current page inspected elements
    pub page_images: Vec<PdfImageInfo>,
    pub page_vectors: Vec<PdfVectorObject>,
    pub page_text_runs: Vec<TextRunInfo>,
    pub page_links: Vec<PdfLinkInfo>,
    pub doc_fonts: Vec<PdfFontInfo>,
    pub metadata: PdfMetadata,
    pub disk_file_size_bytes: Option<u64>,
    pub catalog_attrs: PdfCatalogAttributes,
    pub digital_signatures: Vec<DigitalSignatureInfo>,
    pub catalog_sig_perms: CatalogSignaturePerms,
    pub os_file_props: OsFileProperties,
    pub previous_versions: Vec<PdfRevisionVersion>,
    pub filename_draft: String,
    pub fs_created_draft: String,
    pub fs_modified_draft: String,
    pub fs_accessed_draft: String,
    pub fs_readonly_draft: bool,
    pub fs_hidden_draft: bool,
    pub fs_archive_draft: bool,
    pub visual_layout: PageVisualLayout,

    // Selection & transform interaction state
    pub selected_image_idx: Option<usize>,
    pub selected_vector_idx: Option<usize>,
    pub selected_text_idx: Option<usize>,
    pub selected_link_idx: Option<usize>,
    pub selected_visual_object_index: Option<usize>,
    pub selected_visual_objects: BTreeSet<usize>,
    pub marquee_start_screen: Option<egui::Pos2>,
    pub marquee_curr_screen: Option<egui::Pos2>,
    pub lasso_points_screen: Vec<egui::Pos2>,
    pub handle_drag: Option<HandleDragState>,
    pub aspect_lock: bool,

    pub edit_text_buffer: String,
    pub inline_edit_active: bool,
    pub inline_edit_request_focus: bool,
    pub drag_start_pdf: Option<(f64, f64)>,
    pub drag_delta_pt: (f64, f64),
    pub missing_glyph_notice: Option<String>,
    pub copied_text_style: Option<CopiedTextStyle>,

    // Clipboard tab & drag state
    pub clipboard_items: Vec<ClipboardItem>,
    pub active_clipboard_id: Option<u64>,
    pub next_clipboard_id: u64,
    pub dragging_clipboard_id: Option<u64>,
    pub dragging_page_idx: Option<usize>,

    // Tool inputs & Shape defaults
    pub textbox_draft: String,
    pub textbox_font: String,
    pub textbox_size: f64,
    pub active_shape_kind: ShapeKind,
    pub shape_fill_enabled: bool,
    pub shape_fill_rgba: [u8; 4],
    pub shape_stroke_enabled: bool,
    pub shape_stroke_rgba: [u8; 4],
    pub shape_stroke_width: f32,
    pub shape_corner_radius: f32,
    pub show_shapes_tray: bool,
    pub shape_draw_start_pdf: Option<(f64, f64)>,
    pub shape_draw_curr_pdf: Option<(f64, f64)>,

    pub link_uri_draft: String,
    pub show_add_link_modal: bool,
    pub link_target_is_page: bool,
    pub link_target_page_draft: usize,
    pub link_pending_rect: Option<[f64; 4]>,

    // QR / Barcode scan modal state
    pub show_code_scan_modal: bool,
    pub code_scan_results: Vec<DecodedCode>,
    pub code_scan_source_label: String,
    pub code_scan_source_rect: Option<[f64; 4]>,

    pub signer_name: String,
    pub typed_signature: String,
    pub sig_strokes: Vec<Vec<(f32, f32)>>,
    pub cur_sig_stroke: Vec<(f32, f32)>,
    pub pending_image_bytes: Option<Vec<u8>>,
    pub target_paper: PaperSize,
    pub custom_paper_w: f64,
    pub custom_paper_h: f64,
    pub custom_paper_unit: PaperUnit,
    pub page_resize_mode: ResizeMode,
    pub page_export_dpi: u32,
    pub layers_hide_background: bool,
    pub dragging_layer_obj_idx: Option<usize>,

    // Font switcher & enhanced OCR state
    pub text_font_search: String,
    pub text_font_bold: bool,
    pub text_font_italic: bool,
    pub ocr_languages: Vec<String>,
    pub ocr_selected_lang: String,
    pub ocr_dpi: u32,
    pub ocr_replace_background: bool,
    pub ocr_mimic_scan: bool,
    pub ocr_generate_font: bool,
    pub ocr_mode: OcrMode,
    pub ocr_in_progress: bool,
    pub ocr_last_summary: Option<String>,
    pub ocr_suggested_fonts: Vec<String>,
    pub ocr_generated_ttf: Option<Vec<u8>>,
    pub ocr_generated_chars: Vec<char>,
    pub ocr_rx: Option<Receiver<OcrAsyncResult>>,
    pub generated_vector_fonts: Vec<GeneratedVectorFont>,
    pub glyph_atlases: Vec<ScannedGlyphAtlas>,
    pub atlas_fields: Vec<AtlasTextField>,
    pub next_font_asset_id: u64,

    // Box OCR preview & word-marquee selection overlay
    pub box_ocr_drag_start_pt: Option<(f64, f64)>,
    pub box_ocr_drag_curr_pt: Option<(f64, f64)>,
    pub box_ocr_select_start_pt: Option<(f64, f64)>,
    pub box_ocr_select_curr_pt: Option<(f64, f64)>,
    pub box_ocr_in_progress: bool,
    pub box_ocr_result: Option<BoxOcrResult>,
    pub box_ocr_selected_words: BTreeSet<usize>,
    pub box_ocr_rx: Option<Receiver<Result<BoxOcrResult, String>>>,

    // Ribbon command search, User Guide & About modals
    pub show_guide_on_startup: bool,
    pub show_guide_modal: bool,
    pub show_about_modal: bool,
    pub guide_selected_tab: usize,
    pub guide_search_query: String,
    pub ribbon_search_query: String,
    pub ribbon_search_open: bool,
    pub ribbon_search_focus_req: bool,
    pub ribbon_search_selected_idx: usize,

    // Document layout & multi-view split state
    pub doc_layout_mode: PageLayoutMode,
    pub doc_grid_cols: usize,
    pub doc_grid_order: GridTileOrder,
    pub doc_grid_gap_px: f32,
    pub multi_view_split: MultiViewSplit,
    pub split_ratio_x: f32,
    pub split_ratio_y: f32,
    pub doc_views: Vec<DocumentViewPane>,
    pub active_view_idx: usize,

    // Expandable Find & Replace state
    pub find_target_kind: FindTargetKind,
    pub find_match_mode: FindMatchMode,
    pub find_query: String,
    pub find_case_sensitive: bool,
    pub find_font_filter: String,
    pub find_size_min: f32,
    pub find_size_max: f32,
    pub find_color_filter: [u8; 3],
    pub find_image_sig: Option<u64>,
    pub find_page_scope: FindPageScope,
    pub find_custom_pages: String,
    pub find_replace_expanded: bool,
    pub replace_text: String,
    pub replace_font_name: String,
    pub replace_font_bytes: Option<Vec<u8>>,
    pub replace_color_rgb: [u8; 3],
    pub replace_apply_color: bool,
    pub replace_apply_font: bool,
    pub replace_image_bytes: Option<Vec<u8>>,
    pub replace_image_name: String,
    pub find_results: Vec<FindMatch>,
    pub find_active_idx: Option<usize>,

    pub clipboard_last_copied_os_text: Option<String>,

    // Watermark dialog state
    pub show_watermark_modal: bool,
    pub wm_is_image: bool,
    pub wm_text: String,
    pub wm_font: String,
    pub wm_size_pt: f64,
    pub wm_color_rgb: [u8; 3],
    pub wm_image_bytes: Option<Vec<u8>>,
    pub wm_image_name: String,
    pub wm_image_width_pt: f64,
    pub wm_scale: f32,
    pub wm_angle_deg: f32,
    pub wm_opacity: f32,
    pub wm_tiled: bool,
    pub wm_anchor: WatermarkAnchor,
    pub wm_offset_x_pt: f64,
    pub wm_offset_y_pt: f64,
    pub wm_gap_x_pt: f64,
    pub wm_gap_y_pt: f64,
    pub wm_stagger: bool,
    pub wm_margin_pt: f64,
    pub wm_behind: bool,
    pub wm_scope: u8,

    // MCP Guide state
    pub mcp_test_status: Option<String>,
    pub mcp_filter: String,

    // Combine / Merge & Print dialogs
    pub show_merge_modal: bool,
    pub merge_entries: Vec<MergeEntry>,
    pub merge_preview_textures: HashMap<(String, usize), egui::TextureHandle>,
    pub show_print_modal: bool,
    pub print_state: PrintDialogState,

    // Render pipeline
    pub renderer: Arc<HybridRenderer>,
    pub render_worker: RenderWorker,
    pub render_cache: RenderCache,
    pub textures: HashMap<(u64, usize, u32), egui::TextureHandle>,
    pub thumb_textures: HashMap<(u64, usize), egui::TextureHandle>,
    pub last_page_texture: Option<(usize, egui::TextureHandle)>,
    pub page_revisions: HashMap<usize, u64>,
    pub last_zoom_change_time: Option<Instant>,
    pub rendered_page_dimensions: HashMap<usize, (f64, f64)>,

    // Font viewer panel state
    pub font_viewer_selected: Option<ViewedFontRef>,
    pub font_viewer_search: String,
    pub font_viewer_specimen: String,
    pub font_viewer_size: f32,
    pub font_viewer_cached_key: String,
    pub font_viewer_cached_glyphs: Vec<char>,
    pub font_viewer_atlas_textures: HashMap<(u64, char), egui::TextureHandle>,
    pub font_viewer_active_style_idx: usize,

    // Tables & Formulas extractors
    pub extracted_tables: Vec<ExtractedTable>,
    pub active_table_idx: usize,
    pub table_merge_multipage: bool,
    pub table_range_start: usize,
    pub table_range_end: usize,
    pub next_table_id: u64,
    pub extracted_formulas: Vec<ExtractedFormula>,
    pub active_formula_idx: usize,
    pub formula_export_format: FormulaFormat,
    pub next_formula_id: u64,

    // Dedicated QR / Barcode panel & Webcam Scanner studio
    pub codes_state: CodesPanelState,
    pub scanner_state: ScannerPanelState,

    // Multi-page visual inspection & cross-page selection + Box region capture
    pub page_visual_cache: HashMap<(u64, usize), PageVisualLayout>,
    pub multi_page_selection: BTreeMap<usize, BTreeSet<usize>>,
    pub box_region_drag_start_pt: Option<(usize, f64, f64)>,
    pub box_region_drag_curr_pt: Option<(usize, f64, f64)>,

    // Shortcuts & Panel placement / hover preview
    pub shortcuts: ShortcutRegistry,
    pub recording_shortcut_id: Option<String>,
    pub panel_open_targets: BTreeMap<PanelId, PanelOpenTarget>,
    pub disabled_mods: BTreeSet<String>,
    pub hovered_menu_panel: Option<(PanelId, Option<PanelOpenTarget>)>,

    // Fullscreen & Presentation Mode
    pub window_fullscreen: bool,
    pub start_fullscreen: bool,
    pub auto_present_on_open: bool,
    pub presentation: PresentationState,

    // UI / Themes / Mods / Logs
    pub theme: ThemeManager,
    pub layout: WorkspaceLayout,
    pub pending_layout_actions: Vec<LayoutAction>,
    pub visible_panels_snapshot: BTreeSet<PanelId>,
    pub mods: Vec<LoadedMod>,
    pub logs: Vec<String>,
    pub status_message: String,
    pub cache_budget_mb: usize,
}

impl AppState {
    pub fn new(initial_file: Option<&Path>, initial_theme: Option<&Path>) -> Self {
        Self::new_with_options(&crate::LaunchOptions {
            initial_file: initial_file.map(|p| p.to_path_buf()),
            initial_theme: initial_theme.map(|p| p.to_path_buf()),
            ..Default::default()
        })
    }

    pub fn new_with_options(opts: &crate::LaunchOptions) -> Self {
        let initial_file = opts.initial_file.as_deref();
        let initial_theme = opts.initial_theme.as_deref();
        let root = crate::theme::portable_root();
        let mods = discover_mods(&root.join("mods"));
        let theme = ThemeManager::new(initial_theme, &mods);
        let zoom = theme.active.zoom.default_zoom;
        let renderer = Arc::new(HybridRenderer::new());
        let render_worker = RenderWorker::spawn(Arc::clone(&renderer));
        let layout = WorkspaceLayout::load_or_default(&root.join("workspace_layout.json"));
        let ocr_langs = vec!["Auto".to_string(), "en-US".to_string()];
        let detected_ppi = detect_monitor_physical_ppi();
        let prefs_path = root.join("display_prefs.json");
        let saved_prefs = std::fs::read_to_string(&prefs_path)
            .ok()
            .and_then(|s| serde_json::from_str::<DisplayPrefs>(&s).ok());
        let (
            show_rulers,
            ruler_unit,
            monitor_physical_ppi,
            show_guide_on_startup,
            panel_open_targets,
            disabled_mods,
            start_fullscreen,
            auto_present_on_open,
            presentation_backdrop,
            presentation_transition,
        ) = if let Some(p) = saved_prefs {
            (
                p.show_rulers,
                p.ruler_unit,
                p.monitor_physical_ppi.clamp(48.0, 500.0),
                p.show_guide_on_startup,
                p.panel_open_targets,
                p.disabled_mods,
                p.start_fullscreen,
                p.auto_present_on_open,
                p.presentation_backdrop,
                p.presentation_transition,
            )
        } else {
            (
                true,
                RulerUnit::Mm,
                detected_ppi.unwrap_or(96.0),
                true,
                default_panel_open_targets(),
                BTreeSet::new(),
                false,
                false,
                PresentationBackdrop::default(),
                SlideTransition::default(),
            )
        };
        let mut presentation = PresentationState::default();
        presentation.backdrop = presentation_backdrop;
        presentation.transition = presentation_transition;
        let mut shortcuts = ShortcutRegistry::load_or_default(&root.join("shortcuts.json"));
        for m in &mods {
            if !disabled_mods.contains(&m.manifest.id) {
                shortcuts.merge_mod_shortcuts(&m.manifest.shortcuts, &m.manifest.id);
            }
        }

        let pdfium_status = if renderer.is_pdfium_active() {
            format!("PDFium active ({})", renderer.pdfium_source().unwrap_or("ok"))
        } else {
            "PDFium DLL not found — structural wireframe fallback active".into()
        };

        let mut state = Self {
            tabs: vec![TabSlot {
                id: 1,
                title: "Start".into(),
                snapshot: None,
            }],
            active_tab_idx: 0,
            next_tab_id: 2,
            renaming_tab_id: None,
            rename_tab_buffer: String::new(),
            dragging_tab_id: None,

            handle: None,
            project: None,
            history: EditHistory::default(),
            doc_revision: 1,
            cached_pdf_bytes: None,
            is_dirty: false,
            lopdf_dirty_from_bytes: false,
            core_inspection_dirty: false,
            fonts_dirty: false,
            show_save_modal: false,
            save_mode_choice: ExportMode::CleanRepack,
            active_page: 0,
            selected_pages: BTreeSet::new(),
            zoom,
            pan_offset: egui::Vec2::ZERO,
            active_tool: ActiveTool::Select,
            select_mode: SelectMode::Box,
            show_rulers,
            ruler_unit,
            monitor_physical_ppi,
            monitor_ppi_detected: detected_ppi,
            measure_anchor_pt: None,
            measure_current_pt: None,
            measure_segments: Vec::new(),
            next_measure_id: 1,
            selected_measure_id: None,
            measure_align_endpoint: MeasureEndpoint::Start,
            show_calibrate_modal: false,
            page_images: Vec::new(),
            page_vectors: Vec::new(),
            page_text_runs: Vec::new(),
            page_links: Vec::new(),
            doc_fonts: Vec::new(),
            metadata: PdfMetadata::default(),
            disk_file_size_bytes: None,
            catalog_attrs: PdfCatalogAttributes::default(),
            digital_signatures: Vec::new(),
            catalog_sig_perms: CatalogSignaturePerms::default(),
            os_file_props: OsFileProperties::default(),
            previous_versions: Vec::new(),
            filename_draft: String::new(),
            fs_created_draft: String::new(),
            fs_modified_draft: String::new(),
            fs_accessed_draft: String::new(),
            fs_readonly_draft: false,
            fs_hidden_draft: false,
            fs_archive_draft: false,
            visual_layout: PageVisualLayout::default(),
            selected_image_idx: None,
            selected_vector_idx: None,
            selected_text_idx: None,
            selected_link_idx: None,
            selected_visual_object_index: None,
            selected_visual_objects: BTreeSet::new(),
            marquee_start_screen: None,
            marquee_curr_screen: None,
            lasso_points_screen: Vec::new(),
            handle_drag: None,
            aspect_lock: false,
            edit_text_buffer: String::new(),
            inline_edit_active: false,
            inline_edit_request_focus: false,
            drag_start_pdf: None,
            drag_delta_pt: (0.0, 0.0),
            missing_glyph_notice: None,
            copied_text_style: None,
            clipboard_items: Vec::new(),
            active_clipboard_id: None,
            next_clipboard_id: 1,
            dragging_clipboard_id: None,
            dragging_page_idx: None,
            textbox_draft: "Annotation text".into(),
            textbox_font: "Helvetica".into(),
            textbox_size: 12.0,
            active_shape_kind: ShapeKind::Rect,
            shape_fill_enabled: true,
            shape_fill_rgba: [59, 130, 246, 255],
            shape_stroke_enabled: true,
            shape_stroke_rgba: [15, 23, 42, 255],
            shape_stroke_width: 1.5,
            shape_corner_radius: 8.0,
            show_shapes_tray: false,
            shape_draw_start_pdf: None,
            shape_draw_curr_pdf: None,
            link_uri_draft: "https://".into(),
            show_add_link_modal: false,
            link_target_is_page: false,
            link_target_page_draft: 1,
            link_pending_rect: None,
            show_code_scan_modal: false,
            code_scan_results: Vec::new(),
            code_scan_source_label: String::new(),
            code_scan_source_rect: None,
            signer_name: "Authorized Signer".into(),
            typed_signature: "Signed".into(),
            sig_strokes: Vec::new(),
            cur_sig_stroke: Vec::new(),
            pending_image_bytes: None,
            target_paper: PaperSize::A4,
            custom_paper_w: 595.28,
            custom_paper_h: 841.89,
            custom_paper_unit: PaperUnit::Mm,
            page_resize_mode: ResizeMode::Fit,
            page_export_dpi: 300,
            layers_hide_background: true,
            dragging_layer_obj_idx: None,
            text_font_search: String::new(),
            text_font_bold: false,
            text_font_italic: false,
            ocr_languages: ocr_langs,
            ocr_selected_lang: "Auto".into(),
            ocr_dpi: 240,
            ocr_replace_background: true,
            ocr_mimic_scan: true,
            ocr_generate_font: false,
            ocr_mode: OcrMode::ApproximateFont,
            ocr_in_progress: false,
            ocr_last_summary: None,
            ocr_suggested_fonts: Vec::new(),
            ocr_generated_ttf: None,
            ocr_generated_chars: Vec::new(),
            ocr_rx: None,
            generated_vector_fonts: Vec::new(),
            glyph_atlases: Vec::new(),
            atlas_fields: Vec::new(),
            next_font_asset_id: 1,
            box_ocr_drag_start_pt: None,
            box_ocr_drag_curr_pt: None,
            box_ocr_select_start_pt: None,
            box_ocr_select_curr_pt: None,
            box_ocr_in_progress: false,
            box_ocr_result: None,
            box_ocr_selected_words: BTreeSet::new(),
            box_ocr_rx: None,
            show_guide_on_startup,
            show_guide_modal: show_guide_on_startup,
            show_about_modal: false,
            guide_selected_tab: 0,
            guide_search_query: String::new(),
            ribbon_search_query: String::new(),
            ribbon_search_open: false,
            ribbon_search_focus_req: false,
            ribbon_search_selected_idx: 0,
            doc_layout_mode: PageLayoutMode::Single,
            doc_grid_cols: 2,
            doc_grid_order: GridTileOrder::RowMajor,
            doc_grid_gap_px: 18.0,
            multi_view_split: MultiViewSplit::Single,
            split_ratio_x: 0.5,
            split_ratio_y: 0.5,
            doc_views: vec![DocumentViewPane {
                page_index: 0,
                zoom,
                pan_offset: egui::Vec2::ZERO,
                layout_mode: PageLayoutMode::Single,
                grid_cols: 2,
            }],
            active_view_idx: 0,
            find_target_kind: FindTargetKind::All,
            find_match_mode: FindMatchMode::Content,
            find_query: String::new(),
            find_case_sensitive: false,
            find_font_filter: String::new(),
            find_size_min: 0.0,
            find_size_max: 0.0,
            find_color_filter: [0, 0, 0],
            find_image_sig: None,
            find_page_scope: FindPageScope::AllPages,
            find_custom_pages: String::new(),
            find_replace_expanded: false,
            replace_text: String::new(),
            replace_font_name: "Helvetica".into(),
            replace_font_bytes: None,
            replace_color_rgb: [0, 0, 0],
            replace_apply_color: false,
            replace_apply_font: false,
            replace_image_bytes: None,
            replace_image_name: String::new(),
            find_results: Vec::new(),
            find_active_idx: None,
            clipboard_last_copied_os_text: None,
            show_watermark_modal: false,
            wm_is_image: false,
            wm_text: "CONFIDENTIAL".into(),
            wm_font: "Helvetica-Bold".into(),
            wm_size_pt: 44.0,
            wm_color_rgb: [120, 128, 145],
            wm_image_bytes: None,
            wm_image_name: String::new(),
            wm_image_width_pt: 180.0,
            wm_scale: 1.0,
            wm_angle_deg: 35.0,
            wm_opacity: 0.25,
            wm_tiled: true,
            wm_anchor: WatermarkAnchor::Center,
            wm_offset_x_pt: 0.0,
            wm_offset_y_pt: 0.0,
            wm_gap_x_pt: 220.0,
            wm_gap_y_pt: 180.0,
            wm_stagger: true,
            wm_margin_pt: 36.0,
            wm_behind: false,
            wm_scope: 2,
            mcp_test_status: None,
            mcp_filter: String::new(),
            show_merge_modal: false,
            merge_entries: Vec::new(),
            merge_preview_textures: HashMap::new(),
            show_print_modal: false,
            print_state: PrintDialogState::default(),
            renderer,
            render_worker,
            render_cache: RenderCache::new(256, 64),
            textures: HashMap::new(),
            thumb_textures: HashMap::new(),
            last_page_texture: None,
            page_revisions: HashMap::new(),
            last_zoom_change_time: None,
            rendered_page_dimensions: HashMap::new(),
            font_viewer_selected: None,
            font_viewer_search: String::new(),
            font_viewer_specimen: "The quick brown fox jumps over the lazy dog 0123456789".into(),
            font_viewer_size: 22.0,
            font_viewer_cached_key: String::new(),
            font_viewer_cached_glyphs: Vec::new(),
            font_viewer_atlas_textures: HashMap::new(),
            font_viewer_active_style_idx: 0,
            extracted_tables: Vec::new(),
            active_table_idx: 0,
            table_merge_multipage: true,
            table_range_start: 1,
            table_range_end: 5,
            next_table_id: 1,
            extracted_formulas: Vec::new(),
            active_formula_idx: 0,
            formula_export_format: FormulaFormat::Latex,
            next_formula_id: 1,
            codes_state: CodesPanelState::default(),
            scanner_state: ScannerPanelState::default(),
            page_visual_cache: HashMap::new(),
            multi_page_selection: BTreeMap::new(),
            box_region_drag_start_pt: None,
            box_region_drag_curr_pt: None,
            shortcuts,
            recording_shortcut_id: None,
            panel_open_targets,
            disabled_mods,
            hovered_menu_panel: None,
            window_fullscreen: false,
            start_fullscreen,
            auto_present_on_open,
            presentation,
            theme,
            visible_panels_snapshot: layout.visible_panels(),
            pending_layout_actions: Vec::new(),
            layout,
            mods,
            logs: vec![pdfium_status.clone()],
            status_message: pdfium_status,
            cache_budget_mb: 256,
        };

        if let Some(p) = initial_file {
            state.open_path(p);
        }

        let launch_present = opts.present || (initial_file.is_some() && auto_present_on_open);
        if launch_present {
            state.show_guide_modal = false;
            if let Some(slide_one_based) = opts.start_slide {
                if state.page_count() > 0 {
                    let target = slide_one_based.saturating_sub(1).min(state.page_count() - 1);
                    state.set_active_page_fast_presentation(target);
                }
            }
            state.start_presentation(opts.start_slide.is_some());
        } else if opts.fullscreen || start_fullscreen {
            state.window_fullscreen = true;
        }
        state
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.status_message = m.clone();
        self.logs.push(m);
        if self.logs.len() > 250 {
            self.logs.remove(0);
        }
    }

    pub fn new_empty_tab(&mut self) -> u64 {
        self.save_active_tab_snapshot();
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(TabSlot {
            id,
            title: "New Tab".into(),
            snapshot: None,
        });
        self.active_tab_idx = self.tabs.len() - 1;
        self.load_empty_live_state();
        id
    }

    pub fn open_path_in_new_tab(&mut self, path: &Path) {
        if self.handle.is_none() {
            self.open_path(path);
        } else {
            self.new_empty_tab();
            self.open_path(path);
        }
    }

    pub fn switch_tab(&mut self, target_idx: usize) {
        if target_idx >= self.tabs.len() || target_idx == self.active_tab_idx {
            return;
        }
        self.save_active_tab_snapshot();
        self.active_tab_idx = target_idx;
        let snap = self.tabs[target_idx].snapshot.take();
        if let Some(s) = snap {
            self.restore_tab_snapshot(s);
        } else {
            self.load_empty_live_state();
        }
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let closing_id = self.tabs[idx].id;
        self.merge_entries.retain(|m| {
            !matches!(m.source, MergeEntrySource::OpenTab(id) if id == closing_id)
        });
        if self.tabs.len() == 1 {
            self.tabs[0].title = "Start".into();
            self.tabs[0].snapshot = None;
            self.load_empty_live_state();
            return;
        }

        if idx == self.active_tab_idx {
            self.tabs.remove(idx);
            let next_idx = idx.min(self.tabs.len() - 1);
            self.active_tab_idx = next_idx;
            let snap = self.tabs[next_idx].snapshot.take();
            if let Some(s) = snap {
                self.restore_tab_snapshot(s);
            } else {
                self.load_empty_live_state();
            }
        } else {
            self.tabs.remove(idx);
            if idx < self.active_tab_idx {
                self.active_tab_idx -= 1;
            }
        }
    }

    fn restore_tab_snapshot(&mut self, s: DocumentTabSnapshot) {
        self.handle = s.handle;
        self.project = s.project;
        self.history = s.history;
        self.cached_pdf_bytes = s.cached_pdf_bytes;
        self.active_page = s.active_page;
        self.selected_pages = s.selected_pages;
        self.zoom = s.zoom;
        self.pan_offset = s.pan_offset;
        self.is_dirty = s.is_dirty;
        self.lopdf_dirty_from_bytes = s.lopdf_dirty_from_bytes;
        self.page_revisions = s.page_revisions;
        self.disk_file_size_bytes = s.disk_file_size_bytes;
        self.ocr_last_summary = s.ocr_last_summary;
        self.core_inspection_dirty = true;
        self.fonts_dirty = true;
        self.last_page_texture = None;
        self.clear_transient_selection();
        self.doc_revision = self.doc_revision.wrapping_add(1);
        self.textures.clear();
        self.thumb_textures.clear();
        self.refresh_page_inspection();
    }

    fn save_active_tab_snapshot(&mut self) {
        if let Some(slot) = self.tabs.get_mut(self.active_tab_idx) {
            slot.snapshot = Some(DocumentTabSnapshot {
                handle: self.handle.take(),
                project: self.project.take(),
                history: std::mem::take(&mut self.history),
                cached_pdf_bytes: self.cached_pdf_bytes.take(),
                active_page: self.active_page,
                selected_pages: std::mem::take(&mut self.selected_pages),
                zoom: self.zoom,
                pan_offset: self.pan_offset,
                is_dirty: self.is_dirty,
                lopdf_dirty_from_bytes: self.lopdf_dirty_from_bytes,
                page_revisions: std::mem::take(&mut self.page_revisions),
                disk_file_size_bytes: self.disk_file_size_bytes,
                ocr_last_summary: self.ocr_last_summary.take(),
            });
        }
    }

    fn load_empty_live_state(&mut self) {
        self.handle = None;
        self.project = None;
        self.history = EditHistory::default();
        self.cached_pdf_bytes = None;
        self.active_page = 0;
        self.selected_pages.clear();
        self.zoom = self.theme.active.zoom.default_zoom;
        self.pan_offset = egui::Vec2::ZERO;
        self.is_dirty = false;
        self.lopdf_dirty_from_bytes = false;
        self.core_inspection_dirty = false;
        self.fonts_dirty = false;
        self.page_revisions.clear();
        self.disk_file_size_bytes = None;
        self.ocr_last_summary = None;
        self.last_page_texture = None;
        self.rendered_page_dimensions.clear();
        self.clear_transient_selection();
        self.doc_revision = self.doc_revision.wrapping_add(1);
        self.textures.clear();
        self.thumb_textures.clear();
        self.refresh_page_inspection();
    }

    pub fn live_tab_bytes(&self, tab_id: u64) -> Option<Arc<Vec<u8>>> {
        let idx = self.tabs.iter().position(|t| t.id == tab_id)?;
        if idx == self.active_tab_idx {
            self.cached_pdf_bytes.clone()
        } else {
            self.tabs[idx]
                .snapshot
                .as_ref()
                .and_then(|s| s.cached_pdf_bytes.clone())
        }
    }

    pub fn tab_title_by_id(&self, tab_id: u64) -> Option<&str> {
        self.tabs.iter().find(|t| t.id == tab_id).map(|t| t.title.as_str())
    }

    fn sync_tab_title_from_path(&mut self, name: String) {
        if let Some(slot) = self.tabs.get_mut(self.active_tab_idx) {
            slot.title = name;
        }
    }

    pub fn open_path(&mut self, path: &Path) {
        if path.extension().is_some_and(|e| e == "pedeef") || path.is_dir() {
            match SafeProject::open(path) {
                Ok(proj) => {
                    let loaded = match proj.load_working_snapshot() {
                        Ok(Some(bytes)) => PdfDocumentHandle::from_bytes(bytes, proj.source_pdf_path().ok()),
                        _ => match proj.source_pdf_path() {
                            Ok(src) => PdfDocumentHandle::open_mmap(&src),
                            Err(e) => Err(e),
                        },
                    };
                    match loaded {
                        Ok(h) => {
                            let label = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "Project.pedeef".into());
                            self.project = Some(proj);
                            self.install_handle(h, format!("Opened project {}", path.display()));
                            self.sync_tab_title_from_path(label);
                        }
                        Err(e) => self.log(format!("Failed to open project PDF: {e}")),
                    }
                }
                Err(e) => self.log(format!("Failed to open .pedeef project: {e}")),
            }
            return;
        }

        match PdfDocumentHandle::open_mmap(path) {
            Ok(h) => {
                let label = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Document.pdf".into());
                self.project = None;
                self.install_handle(h, format!("Opened {}", path.display()));
                self.sync_tab_title_from_path(label);
            }
            Err(e) => self.log(format!("Open failed: {e}")),
        }
    }

    pub fn new_blank_pdf(&mut self) {
        let mut doc = lopdf::Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let mut page = lopdf::Dictionary::new();
        page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        page.set("Parent", lopdf::Object::Reference(pages_id));
        page.set(
            "MediaBox",
            lopdf::Object::Array(vec![
                lopdf::Object::Integer(0),
                lopdf::Object::Integer(0),
                lopdf::Object::Integer(612),
                lopdf::Object::Integer(792),
            ]),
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

        if let Ok(bytes) = save_document_to_bytes(&mut doc) {
            if let Ok(h) = PdfDocumentHandle::from_bytes(bytes, None) {
                self.project = None;
                self.install_handle(h, "Created new blank PDF");
                self.sync_tab_title_from_path(format!("Untitled-{}.pdf", self.tabs[self.active_tab_idx].id));
            }
        }
    }

    pub fn install_handle(&mut self, mut h: PdfDocumentHandle, log_msg: impl Into<String>) {
        if let Err(e) = h.ensure_loaded_doc() {
            self.log(format!("Index error: {e}"));
            return;
        }
        h.refresh_pages();
        self.handle = Some(h);
        self.disk_file_size_bytes = self
            .active_file_path()
            .and_then(|p| std::fs::metadata(p).map(|m| m.len()).ok());
        self.ocr_last_summary = None;
        self.history.clear();
        self.active_page = 0;
        self.selected_pages.clear();
        self.selected_pages.insert(0);
        self.is_dirty = false;
        self.lopdf_dirty_from_bytes = false;
        self.core_inspection_dirty = true;
        self.fonts_dirty = true;
        self.page_revisions.clear();
        self.disk_file_size_bytes = None;
        self.ocr_last_summary = None;
        self.last_page_texture = None;
        self.rendered_page_dimensions.clear();
        self.clear_transient_selection();
        self.bump_revision();
        self.refresh_page_inspection();
        if self.presentation.active {
            self.presentation.clear_all_annotations();
            self.presentation.blank = crate::presentation::ScreenBlank::None;
            self.presentation.show_grid = false;
            self.presentation.zoom_multiplier = 1.0;
            self.presentation.pan_offset = egui::Vec2::ZERO;
            self.presentation.cached_links_page = None;
            self.presentation.cached_links.clear();
            self.presentation.reset_timer();
            self.presentation.last_slide_change_at = Some(Instant::now());
        }
        self.log(log_msg);
    }

    pub fn active_file_path(&self) -> Option<PathBuf> {
        self.handle
            .as_ref()
            .and_then(|h| h.path().map(|p| p.to_path_buf()))
    }

    pub fn page_count(&self) -> usize {
        self.handle.as_ref().map(|h| h.pages.len()).unwrap_or(0)
    }

    pub fn page_revision(&self, page_index: usize) -> u64 {
        self.page_revisions
            .get(&page_index)
            .copied()
            .unwrap_or(1)
    }

    /// Synchronize lazy `lopdf::Document` if PDFium mutations occurred since last core parse.
    pub fn ensure_core_synced(&mut self) {
        if !self.lopdf_dirty_from_bytes {
            return;
        }
        let Some(bytes) = self.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
            self.lopdf_dirty_from_bytes = false;
            return;
        };
        let orig_path = self.active_file_path();
        if let Ok(mut h) = PdfDocumentHandle::from_bytes(bytes, orig_path) {
            let _ = h.ensure_loaded_doc();
            h.refresh_pages();
            self.handle = Some(h);
            self.lopdf_dirty_from_bytes = false;
        }
    }

    /// Lazily populate `lopdf` inspection lists only when the corresponding panel is open.
    pub fn ensure_panel_inspection_synced(&mut self, need_fonts: bool) {
        if !self.core_inspection_dirty && !(need_fonts && self.fonts_dirty) {
            return;
        }
        self.ensure_core_synced();
        let Some(h) = &self.handle else {
            return;
        };
        let Some(doc) = h.doc() else {
            return;
        };
        let p = self.active_page;
        if self.core_inspection_dirty {
            self.page_images =
                pede_ef_core::ops::images::list_page_images(doc, p).unwrap_or_default();
            self.page_vectors =
                pede_ef_core::ops::vectors::list_page_vectors(doc, p).unwrap_or_default();
            self.page_text_runs =
                pede_ef_core::ops::text::list_page_text_runs(doc, p).unwrap_or_default();
            self.page_links =
                pede_ef_core::ops::links::list_page_links(doc, p).unwrap_or_default();
            self.metadata = read_metadata(doc);
            self.catalog_attrs = read_catalog_attributes(doc);
            self.digital_signatures = list_digital_signatures(doc);
            self.catalog_sig_perms = read_catalog_signature_perms(doc);
            let disk_revs = self
                .handle
                .as_ref()
                .map(|h| detect_pdf_eof_revisions(h.as_bytes()))
                .unwrap_or_default();
            let mem_revs = self
                .cached_pdf_bytes
                .as_ref()
                .map(|b| detect_pdf_eof_revisions(b))
                .unwrap_or_default();
            self.previous_versions = if disk_revs.len() >= mem_revs.len() && !disk_revs.is_empty() {
                disk_revs
            } else {
                mem_revs
            };
            if let Some(fp) = self.active_file_path() {
                let props = read_os_file_properties(&fp);
                self.filename_draft = fp
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.fs_created_draft = format_unix_local(props.created_unix_secs);
                self.fs_modified_draft = format_unix_local(props.modified_unix_secs);
                self.fs_accessed_draft = format_unix_local(props.accessed_unix_secs);
                self.fs_readonly_draft = props.readonly;
                self.fs_hidden_draft = props.hidden;
                self.fs_archive_draft = props.archive;
                self.os_file_props = props;
                self.disk_file_size_bytes = std::fs::metadata(&fp).map(|m| m.len()).ok();
            } else {
                self.os_file_props = OsFileProperties::default();
                self.filename_draft.clear();
            }
            self.core_inspection_dirty = false;
        }
        if need_fonts && self.fonts_dirty {
            self.doc_fonts = pede_ef_core::ops::fonts::inspect_fonts(doc, None).unwrap_or_default();
            self.fonts_dirty = false;
        }
    }

    pub fn latest_pdf_bytes(&mut self) -> Option<Vec<u8>> {
        if self.lopdf_dirty_from_bytes {
            if let Some(b) = &self.cached_pdf_bytes {
                return Some(b.as_ref().clone());
            }
        }
        self.snapshot_before_mutation()
            .or_else(|| self.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()))
    }

    pub fn save_in_place(&mut self) {
        let Some(path) = self.active_file_path() else {
            self.show_save_modal = true;
            return;
        };
        let Some(bytes) = self.latest_pdf_bytes() else {
            self.log("Nothing to save.");
            return;
        };
        // Release Windows mmap read handle cleanly before overwriting target path
        self.handle = None;
        match atomic_write(&path, &bytes) {
            Ok(()) => {
                match PdfDocumentHandle::open_mmap(&path) {
                    Ok(mut h) => {
                        let _ = h.ensure_loaded_doc();
                        h.refresh_pages();
                        self.handle = Some(h);
                    }
                    Err(_) => {
                        if let Ok(mut h) = PdfDocumentHandle::from_bytes(bytes.clone(), Some(path.clone())) {
                            let _ = h.ensure_loaded_doc();
                            h.refresh_pages();
                            self.handle = Some(h);
                        }
                    }
                }
                self.cached_pdf_bytes = Some(Arc::new(bytes));
                self.disk_file_size_bytes = std::fs::metadata(&path).map(|m| m.len()).ok();
                self.is_dirty = false;
                self.lopdf_dirty_from_bytes = false;
                self.core_inspection_dirty = true;
                self.log(format!("Saved changes to {}", path.display()));
            }
            Err(e) => {
                if let Ok(mut h) = PdfDocumentHandle::from_bytes(bytes, Some(path.clone())) {
                    let _ = h.ensure_loaded_doc();
                    h.refresh_pages();
                    self.handle = Some(h);
                }
                self.log(format!("Save in-place failed: {e}"));
            }
        }
    }

    pub fn save_as_duplicate_and_switch(&mut self, dest_path: &Path) {
        let Some(bytes) = self.latest_pdf_bytes() else {
            self.log("Nothing to save.");
            return;
        };
        let same_as_current = self
            .active_file_path()
            .is_some_and(|cur| cur == dest_path);
        if same_as_current {
            self.save_in_place();
            return;
        }
        match atomic_write(dest_path, &bytes) {
            Ok(()) => {
                self.handle = None;
                self.project = None;
                match PdfDocumentHandle::open_mmap(dest_path) {
                    Ok(mut h) => {
                        let _ = h.ensure_loaded_doc();
                        h.refresh_pages();
                        self.handle = Some(h);
                    }
                    Err(_) => {
                        if let Ok(mut h) =
                            PdfDocumentHandle::from_bytes(bytes.clone(), Some(dest_path.to_path_buf()))
                        {
                            let _ = h.ensure_loaded_doc();
                            h.refresh_pages();
                            self.handle = Some(h);
                        }
                    }
                }
                self.cached_pdf_bytes = Some(Arc::new(bytes));
                self.disk_file_size_bytes = std::fs::metadata(dest_path).map(|m| m.len()).ok();
                let title = dest_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Copy.pdf".into());
                self.sync_tab_title_from_path(title);
                self.is_dirty = false;
                self.lopdf_dirty_from_bytes = false;
                self.core_inspection_dirty = true;
                self.log(format!(
                    "Saved new copy & switched active document to {}",
                    dest_path.display()
                ));
            }
            Err(e) => {
                self.log(format!("Save copy failed: {e}"));
            }
        }
    }

    pub fn snapshot_before_mutation(&mut self) -> Option<Vec<u8>> {
        self.ensure_core_synced();
        let h = self.handle.as_mut()?;
        let doc = h.ensure_loaded_doc().ok()?;
        save_document_to_bytes(doc).ok()
    }

    pub fn commit_mutation(&mut self, label: impl Into<String>, before_bytes: Option<Vec<u8>>) {
        let label = label.into();
        if let Some(prev) = before_bytes {
            self.history.push(label.clone(), prev);
        }
        if let Some(h) = &mut self.handle {
            h.refresh_pages();
        }
        self.is_dirty = true;
        self.lopdf_dirty_from_bytes = false;
        self.core_inspection_dirty = true;
        self.fonts_dirty = true;
        let cnt = self.page_count();
        if cnt > 0 && self.active_page >= cnt {
            self.active_page = cnt - 1;
        }
        self.bump_revision();
        self.refresh_page_inspection();
        if let Some(proj) = &mut self.project {
            let _ = proj.record_op(&label, serde_json::json!({ "page": self.active_page }));
            if let Some(bytes) = &self.cached_pdf_bytes {
                let _ = proj.save_recovery_snapshot(bytes);
            }
        }
        self.log(label);
    }

    pub fn undo(&mut self) {
        let Some(curr) = self.latest_pdf_bytes() else {
            return;
        };
        let label = self
            .history
            .undo_labels()
            .last()
            .copied()
            .unwrap_or("Edit step")
            .to_owned();
        let Some(entry) = self.history.undo(label.clone(), curr) else {
            return;
        };
        let path = self.active_file_path();
        if let Ok(mut h) = PdfDocumentHandle::from_bytes(entry.pdf_snapshot.clone(), path) {
            let _ = h.ensure_loaded_doc();
            h.refresh_pages();
            self.handle = Some(h);
            let cnt = self.page_count();
            if cnt > 0 && self.active_page >= cnt {
                self.active_page = cnt - 1;
                self.last_page_texture = None;
            }
            self.is_dirty = true;
            self.lopdf_dirty_from_bytes = false;
            self.core_inspection_dirty = true;
            self.fonts_dirty = true;
            self.doc_revision = self.doc_revision.wrapping_add(1);
            self.page_visual_cache.clear();
            self.multi_page_selection.clear();
            self.textures.clear();
            self.thumb_textures.clear();
            for p in 0..cnt {
                self.page_revisions.insert(p, self.doc_revision);
            }
            self.print_state.preview_cache.clear();
            self.render_worker.clear_pending_for_revision(self.doc_revision);
            self.cached_pdf_bytes = Some(Arc::new(entry.pdf_snapshot));
            self.refresh_page_inspection();
            self.log(format!("Undo: {label}"));
        }
    }

    pub fn redo(&mut self) {
        let Some(curr) = self.latest_pdf_bytes() else {
            return;
        };
        let label = self
            .history
            .redo_labels()
            .last()
            .copied()
            .unwrap_or("Edit step")
            .to_owned();
        let Some(entry) = self.history.redo(label.clone(), curr) else {
            return;
        };
        let path = self.active_file_path();
        if let Ok(mut h) = PdfDocumentHandle::from_bytes(entry.pdf_snapshot.clone(), path) {
            let _ = h.ensure_loaded_doc();
            h.refresh_pages();
            self.handle = Some(h);
            let cnt = self.page_count();
            if cnt > 0 && self.active_page >= cnt {
                self.active_page = cnt - 1;
                self.last_page_texture = None;
            }
            self.is_dirty = true;
            self.lopdf_dirty_from_bytes = false;
            self.core_inspection_dirty = true;
            self.fonts_dirty = true;
            self.doc_revision = self.doc_revision.wrapping_add(1);
            self.page_visual_cache.clear();
            self.multi_page_selection.clear();
            self.textures.clear();
            self.thumb_textures.clear();
            for p in 0..cnt {
                self.page_revisions.insert(p, self.doc_revision);
            }
            self.print_state.preview_cache.clear();
            self.render_worker.clear_pending_for_revision(self.doc_revision);
            self.cached_pdf_bytes = Some(Arc::new(entry.pdf_snapshot));
            self.refresh_page_inspection();
            self.log(format!("Redo: {label}"));
        }
    }

    pub fn jump_history_to(&mut self, target_undo_len: usize) {
        let cur_len = self.history.undo_labels().len();
        if target_undo_len < cur_len {
            for _ in 0..(cur_len - target_undo_len) {
                self.undo();
            }
        } else if target_undo_len > cur_len {
            for _ in 0..(target_undo_len - cur_len) {
                self.redo();
            }
        }
    }

    pub fn bump_revision(&mut self) {
        self.doc_revision = self.doc_revision.wrapping_add(1);
        self.page_visual_cache.clear();
        self.textures.clear();
        self.thumb_textures.clear();
        for p in 0..self.page_count() {
            self.page_revisions.insert(p, self.doc_revision);
        }
        self.print_state.preview_cache.clear();
        self.render_worker.clear_pending_for_revision(self.doc_revision);

        if let Some(h) = &mut self.handle {
            if let Some(doc) = h.doc_mut() {
                if let Ok(bytes) = save_document_to_bytes(doc) {
                    self.cached_pdf_bytes = Some(Arc::new(bytes));
                    return;
                }
            }
            self.cached_pdf_bytes = Some(Arc::new(h.as_bytes().to_vec()));
        } else {
            self.cached_pdf_bytes = None;
        }
    }

    pub fn clear_transient_selection(&mut self) {
        self.selected_visual_object_index = None;
        self.selected_visual_objects.clear();
        self.multi_page_selection.clear();
        self.selected_image_idx = None;
        self.selected_vector_idx = None;
        self.selected_text_idx = None;
        self.selected_link_idx = None;
        self.inline_edit_active = false;
        self.drag_start_pdf = None;
        self.handle_drag = None;
        self.marquee_start_screen = None;
        self.marquee_curr_screen = None;
        self.lasso_points_screen.clear();
        self.shape_draw_start_pdf = None;
        self.shape_draw_curr_pdf = None;
        self.box_region_drag_start_pt = None;
        self.box_region_drag_curr_pt = None;
    }

    pub fn set_single_visual_selection(&mut self, obj_idx: Option<usize>) {
        self.selected_visual_objects.clear();
        self.multi_page_selection.clear();
        self.selected_visual_object_index = obj_idx;
        if let Some(i) = obj_idx {
            self.selected_visual_objects.insert(i);
            self.multi_page_selection
                .entry(self.active_page)
                .or_default()
                .insert(i);
        }
    }

    pub fn select_on_page(&mut self, page_index: usize, obj_idx: usize) {
        self.multi_page_selection
            .entry(page_index)
            .or_default()
            .insert(obj_idx);
        if page_index == self.active_page {
            self.selected_visual_objects.insert(obj_idx);
            self.selected_visual_object_index = Some(obj_idx);
        }
    }

    pub fn total_selected_count(&self) -> usize {
        let multi: usize = self.multi_page_selection.values().map(|s| s.len()).sum();
        multi.max(self.active_selected_indices().len())
    }

    pub fn get_or_inspect_page_visual(&mut self, page_index: usize) -> Option<PageVisualLayout> {
        if page_index == self.active_page && self.visual_layout.page_index == page_index {
            self.page_visual_cache
                .insert((self.doc_revision, page_index), self.visual_layout.clone());
            return Some(self.visual_layout.clone());
        }
        let key = (self.doc_revision, page_index);
        if let Some(cached) = self.page_visual_cache.get(&key) {
            return Some(cached.clone());
        }
        let bytes = self.cached_pdf_bytes.as_ref()?;
        let insp = self
            .renderer
            .inspect_page_visual_objects(bytes, page_index)
            .ok()?;
        if insp.width_pt > 0.0 && insp.height_pt > 0.0 {
            self.rendered_page_dimensions
                .insert(page_index, (insp.width_pt, insp.height_pt));
        }
        self.page_visual_cache.insert(key, insp.clone());
        Some(insp)
    }

    pub fn toggle_visual_selection(&mut self, obj_idx: usize) {
        if self.selected_visual_objects.contains(&obj_idx) {
            self.selected_visual_objects.remove(&obj_idx);
            if let Some(s) = self.multi_page_selection.get_mut(&self.active_page) {
                s.remove(&obj_idx);
                if s.is_empty() {
                    self.multi_page_selection.remove(&self.active_page);
                }
            }
            if self.selected_visual_object_index == Some(obj_idx) {
                self.selected_visual_object_index =
                    self.selected_visual_objects.iter().next_back().copied();
            }
        } else {
            self.selected_visual_objects.insert(obj_idx);
            self.multi_page_selection
                .entry(self.active_page)
                .or_default()
                .insert(obj_idx);
            self.selected_visual_object_index = Some(obj_idx);
        }
    }

    pub fn active_selected_indices(&self) -> Vec<usize> {
        if !self.selected_visual_objects.is_empty() {
            self.selected_visual_objects.iter().copied().collect()
        } else if let Some(idx) = self.selected_visual_object_index {
            vec![idx]
        } else {
            Vec::new()
        }
    }

    pub fn selected_visual_object(&self) -> Option<&VisualPageObject> {
        let idx = self
            .selected_visual_object_index
            .or_else(|| self.selected_visual_objects.iter().next().copied())?;
        self.visual_layout
            .objects
            .iter()
            .find(|o| o.object_index == idx)
    }

    pub fn selection_union_bounds_pt(&self) -> Option<[f64; 4]> {
        let sel = self.active_selected_indices();
        if sel.is_empty() {
            return None;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut count = 0;
        for o in &self.visual_layout.objects {
            if sel.contains(&o.object_index) {
                min_x = min_x.min(o.x_pt);
                min_y = min_y.min(o.y_pt);
                max_x = max_x.max(o.x_pt + o.width_pt);
                max_y = max_y.max(o.y_pt + o.height_pt);
                count += 1;
            }
        }
        if count == 0 {
            None
        } else {
            Some([
                min_x,
                min_y,
                (max_x - min_x).max(1.0),
                (max_y - min_y).max(1.0),
            ])
        }
    }

    pub fn copy_selection_to_clipboard(&mut self) {
        let indices = self.active_selected_indices();
        let Some(bytes) = self.cached_pdf_bytes.clone() else {
            return;
        };
        if indices.is_empty() {
            // Fallback to core-level selected text/image/vector if PDFium selection wasn't set
            if let Some(ti) = self.selected_text_idx {
                if let Some(run) = self.page_text_runs.get(ti) {
                    let txt = run.text.clone();
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(txt.clone());
                    }
                    self.clipboard_last_copied_os_text = Some(txt.trim().to_string());
                    self.add_external_text_to_clipboard(txt);
                    return;
                }
            }
            if let Some(ii) = self.selected_image_idx {
                if let Some(im) = self.page_images.get(ii).cloned() {
                    self.ensure_core_synced();
                    if let Some(doc) = self.handle.as_ref().and_then(|h| h.doc()) {
                        if let Ok((w, h, rgba)) = extract_image_rgba(doc, im.object_id) {
                            if let Ok(mut cb) = arboard::Clipboard::new() {
                                let _ = cb.set_image(arboard::ImageData {
                                    width: w as usize,
                                    height: h as usize,
                                    bytes: std::borrow::Cow::Owned(rgba.clone()),
                                });
                            }
                            let mut png = Vec::new();
                            if let Some(ri) = image::RgbaImage::from_raw(w, h, rgba) {
                                let _ = image::DynamicImage::ImageRgba8(ri)
                                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
                            }
                            if !png.is_empty() {
                                self.add_external_image_to_clipboard(png, im.xobject_name);
                                return;
                            }
                        }
                    }
                }
            }
            if let Some(vi) = self.selected_vector_idx {
                if let Some(vec_obj) = self.page_vectors.get(vi).cloned() {
                    let ph = self.visual_layout.height_pt.max(792.0);
                    let svg = export_vector_to_svg(&vec_obj, ph);
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(svg.clone());
                    }
                    self.clipboard_last_copied_os_text = Some(svg.trim().to_string());
                    self.add_external_text_to_clipboard(svg);
                    return;
                }
            }
            return;
        }
        let Some([orig_x, orig_y, w, h]) = self.selection_union_bounds_pt() else {
            return;
        };

        let mut preview_text: Option<String> = None;
        let mut label = if indices.len() == 1 {
            if let Some(vo) = self.visual_layout.objects.iter().find(|o| o.object_index == indices[0]) {
                match vo.kind {
                    VisualObjectKind::Text => {
                        let t = vo.text.clone().unwrap_or_default();
                        preview_text = Some(t.clone());
                        format!("Text: \"{}\"", t.chars().take(28).collect::<String>())
                    }
                    VisualObjectKind::Image => format!("Image #{idx}", idx = vo.object_index),
                    VisualObjectKind::Path => format!("Vector #{idx}", idx = vo.object_index),
                    VisualObjectKind::Form => format!("Form #{idx}", idx = vo.object_index),
                }
            } else {
                "Object".into()
            }
        } else {
            format!("{} Selected Objects", indices.len())
        };
        if label.len() > 38 {
            label.truncate(38);
            label.push('…');
        }

        if let Some(txt) = &preview_text {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(txt.clone());
            }
            self.clipboard_last_copied_os_text = Some(txt.trim().to_string());
        } else if indices.len() == 1 {
            if let Some(vo) = self.visual_layout.objects.iter().find(|o| o.object_index == indices[0]) {
                if vo.kind == VisualObjectKind::Image {
                    if let Ok(img) = self.renderer.extract_visual_image(
                        &bytes,
                        self.active_page,
                        vo.object_index,
                        pede_ef_render::ImageExtractMode::ProcessedTransparent,
                    ) {
                        if let Ok(dyn_im) = image::load_from_memory(&img.bytes) {
                            let rgba = dyn_im.to_rgba8();
                            if let Ok(mut cb) = arboard::Clipboard::new() {
                                let _ = cb.set_image(arboard::ImageData {
                                    width: rgba.width() as usize,
                                    height: rgba.height() as usize,
                                    bytes: std::borrow::Cow::Owned(rgba.into_raw()),
                                });
                            }
                        }
                    }
                }
            }
        }

        let id = self.next_clipboard_id;
        self.next_clipboard_id += 1;
        self.clipboard_items.insert(
            0,
            ClipboardItem {
                id,
                label: label.clone(),
                kind: ClipboardItemKind::PdfObjects {
                    source_pdf: bytes,
                    source_page: self.active_page,
                    object_indices: indices,
                    orig_x_pt: orig_x,
                    orig_y_pt: orig_y,
                    width_pt: w,
                    height_pt: h,
                    preview_text,
                },
            },
        );
        if self.clipboard_items.len() > 32 {
            self.clipboard_items.truncate(32);
        }
        self.active_clipboard_id = Some(id);
        self.log(format!("Copied to Clipboard: {label}"));
    }

    pub fn paste_universal(
        &mut self,
        in_place: bool,
        external_text: Option<String>,
        external_image: Option<Arc<egui::ColorImage>>,
        dest_pdf: Option<(f64, f64)>,
    ) {
        if let Some(img) = external_image {
            let w = img.resolution()[0] as u32;
            let h = img.resolution()[1] as u32;
            let raw: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
            let mut png = Vec::new();
            if let Some(ri) = image::RgbaImage::from_raw(w, h, raw) {
                let _ = image::DynamicImage::ImageRgba8(ri)
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
            }
            if !png.is_empty() {
                self.add_external_image_to_clipboard(png, format!("Clipboard {w}x{h}"));
                if let Some(cid) = self.active_clipboard_id {
                    self.paste_clipboard_item(cid, dest_pdf);
                }
                return;
            }
        }

        if let Some(txt) = external_text {
            let trimmed = txt.trim().to_string();
            let matches_internal = self
                .clipboard_last_copied_os_text
                .as_deref()
                .is_some_and(|prev| prev == trimmed);
            if !matches_internal || self.active_clipboard_id.is_none() {
                if trimmed.starts_with("<svg") && trimmed.contains("</svg>") {
                    // Paste SVG directly as native PDF vector object if copied as SVG markup
                    let before = self.snapshot_before_mutation();
                    let page = self.active_page;
                    let (px, py) = dest_pdf.unwrap_or((100.0, 460.0));
                    if let Some(doc) = self.handle.as_mut().and_then(|h| h.doc_mut()) {
                        if add_svg_to_page(
                            doc,
                            page,
                            &trimmed,
                            SvgPlacement {
                                x_pt: px,
                                y_pt: py,
                                width_pt: None,
                                height_pt: None,
                            },
                        )
                        .is_ok()
                        {
                            self.commit_mutation("Pasted SVG vector onto page", before);
                            return;
                        }
                    }
                }
                self.add_external_text_to_clipboard(txt);
                if let Some(cid) = self.active_clipboard_id {
                    self.paste_clipboard_item(cid, dest_pdf);
                }
                return;
            }
        }

        // Fall back to highlighted internal Clipboard tab item (or read OS clipboard on demand)
        if let Some(cid) = self.active_clipboard_id {
            let override_pos = if in_place {
                self.clipboard_items.iter().find(|c| c.id == cid).and_then(|c| {
                    if let ClipboardItemKind::PdfObjects { orig_x_pt, orig_y_pt, .. } = c.kind {
                        Some((orig_x_pt, orig_y_pt))
                    } else {
                        dest_pdf
                    }
                })
            } else {
                dest_pdf
            };
            self.paste_clipboard_item(cid, override_pos);
        } else if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(img) = cb.get_image() {
                let mut png = Vec::new();
                if let Some(ri) = image::RgbaImage::from_raw(
                    img.width as u32,
                    img.height as u32,
                    img.bytes.into_owned(),
                ) {
                    let _ = image::DynamicImage::ImageRgba8(ri)
                        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
                }
                if !png.is_empty() {
                    self.add_external_image_to_clipboard(
                        png,
                        format!("OS Clipboard {}x{}", img.width, img.height),
                    );
                    if let Some(cid) = self.active_clipboard_id {
                        self.paste_clipboard_item(cid, dest_pdf);
                    }
                }
            } else if let Ok(txt) = cb.get_text() {
                if !txt.trim().is_empty() {
                    self.add_external_text_to_clipboard(txt);
                    if let Some(cid) = self.active_clipboard_id {
                        self.paste_clipboard_item(cid, dest_pdf);
                    }
                }
            }
        }
    }

    pub fn add_external_image_to_clipboard(&mut self, bytes: Vec<u8>, name: String) {
        let (w, h) = image::load_from_memory(&bytes)
            .map(|im| (im.width(), im.height()))
            .unwrap_or((128, 128));
        let id = self.next_clipboard_id;
        self.next_clipboard_id += 1;
        self.clipboard_items.insert(
            0,
            ClipboardItem {
                id,
                label: format!("Image: {name} ({w}×{h})"),
                kind: ClipboardItemKind::ExternalImage {
                    bytes: Arc::new(bytes),
                    width_px: w,
                    height_px: h,
                },
            },
        );
        if self.clipboard_items.len() > 32 {
            self.clipboard_items.truncate(32);
        }
        self.active_clipboard_id = Some(id);
        self.log(format!("Added '{name}' to Clipboard tab"));
    }

    pub fn add_external_text_to_clipboard(&mut self, text: String) {
        let preview: String = text.lines().next().unwrap_or("").chars().take(28).collect();
        let id = self.next_clipboard_id;
        self.next_clipboard_id += 1;
        self.clipboard_items.insert(
            0,
            ClipboardItem {
                id,
                label: format!("Note: \"{preview}\""),
                kind: ClipboardItemKind::ExternalText { text },
            },
        );
        if self.clipboard_items.len() > 32 {
            self.clipboard_items.truncate(32);
        }
        self.active_clipboard_id = Some(id);
        self.log("Added text snippet to Clipboard tab");
    }

    pub fn paste_clipboard_item(&mut self, item_id: u64, dest_pdf: Option<(f64, f64)>) {
        let Some(item) = self.clipboard_items.iter().find(|c| c.id == item_id).cloned() else {
            return;
        };
        if self.handle.is_none() {
            return;
        }
        match item.kind {
            ClipboardItemKind::PdfObjects {
                source_pdf,
                source_page,
                object_indices,
                ..
            } => {
                let Some(target_bytes) = self.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
                    return;
                };
                match self.renderer.paste_objects_from_pdf(
                    &target_bytes,
                    self.active_page,
                    &source_pdf,
                    source_page,
                    &object_indices,
                    dest_pdf.map(|(x, _)| x),
                    dest_pdf.map(|(_, y)| y),
                ) {
                    Ok((new_bytes, inserted)) => {
                        self.apply_pdfium_mutation(format!("Pasted {}", item.label), new_bytes);
                        self.selected_visual_objects = inserted.iter().copied().collect();
                        self.selected_visual_object_index = inserted.last().copied();
                    }
                    Err(e) => self.log(format!("Paste failed: {e}")),
                }
            }
            ClipboardItemKind::ExternalImage { bytes, width_px, height_px } => {
                let before = self.snapshot_before_mutation();
                let page = self.active_page;
                let (px, py) = dest_pdf.unwrap_or((120.0, 420.0));
                let _ = (width_px, height_px);
                let placement = fit_image_placement(&bytes, px, py, 160.0, false);
                if let Some(doc) = self.handle.as_mut().and_then(|h| h.doc_mut()) {
                    if add_image_to_page(doc, page, &bytes, placement).is_ok() {
                        self.commit_mutation(format!("Pasted {}", item.label), before);
                    }
                }
            }
            ClipboardItemKind::ExternalText { text } => {
                let before = self.snapshot_before_mutation();
                let page = self.active_page;
                let (px, py) = dest_pdf.unwrap_or((100.0, 500.0));
                let spec = TextBoxSpec {
                    x_pt: px,
                    y_pt: py,
                    width_pt: 240.0,
                    height_pt: 60.0,
                    text,
                    font_name: self.textbox_font.clone(),
                    font_size: self.textbox_size,
                    color_rgb: [0, 0, 0],
                    bg_color_rgb: None,
                    border_color_rgb: None,
                    rotation_deg: 0.0,
                    align: TextAlign::Left,
                };
                if let Some(doc) = self.handle.as_mut().and_then(|h| h.doc_mut()) {
                    if add_text_box(doc, page, &spec).is_ok() {
                        self.commit_mutation("Pasted text snippet", before);
                    }
                }
            }
        }
    }

    pub fn duplicate_selection(&mut self) {
        let indices = self.active_selected_indices();
        if indices.is_empty() {
            return;
        }
        let Some(bytes) = self.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
            return;
        };
        match self.renderer.paste_objects_from_pdf(
            &bytes,
            self.active_page,
            &bytes,
            self.active_page,
            &indices,
            None,
            None,
        ) {
            Ok((new_bytes, inserted)) => {
                self.apply_pdfium_mutation(
                    format!("Duplicated {} object(s)", indices.len()),
                    new_bytes,
                );
                self.selected_visual_objects = inserted.iter().copied().collect();
                self.selected_visual_object_index = inserted.last().copied();
            }
            Err(e) => self.log(format!("Duplicate failed: {e}")),
        }
    }

    pub fn select_similar_objects(&mut self, mode: SelectSimilarMode) {
        let Some(anchor) = self.selected_visual_object().cloned() else {
            return;
        };
        let mut matched = BTreeSet::new();
        for o in &self.visual_layout.objects {
            let is_match = match mode {
                SelectSimilarMode::SameImage => {
                    anchor.kind == VisualObjectKind::Image
                        && o.kind == VisualObjectKind::Image
                        && ((anchor.image_signature.is_some()
                            && o.image_signature == anchor.image_signature)
                            || ((o.width_pt - anchor.width_pt).abs() < 1.5
                                && (o.height_pt - anchor.height_pt).abs() < 1.5))
                }
                SelectSimilarMode::SameTextContent => {
                    anchor.kind == VisualObjectKind::Text
                        && o.kind == VisualObjectKind::Text
                        && o.text == anchor.text
                }
                SelectSimilarMode::SameTextFormatting => {
                    anchor.kind == VisualObjectKind::Text
                        && o.kind == VisualObjectKind::Text
                        && o.font_name == anchor.font_name
                        && (o.font_size_pt.unwrap_or(12.0) - anchor.font_size_pt.unwrap_or(12.0)).abs()
                            < 0.5
                        && o.fill_rgba == anchor.fill_rgba
                }
                SelectSimilarMode::SameColor => {
                    (anchor.fill_rgba.is_some() && o.fill_rgba == anchor.fill_rgba)
                        || (anchor.is_stroked
                            && o.is_stroked
                            && anchor.stroke_rgba.is_some()
                            && o.stroke_rgba == anchor.stroke_rgba)
                }
            };
            if is_match {
                matched.insert(o.object_index);
            }
        }
        if !matched.is_empty() {
            let count = matched.len();
            self.selected_visual_objects = matched;
            self.selected_visual_object_index = Some(anchor.object_index);
            self.inline_edit_active = false;
            self.log(format!("Selected {count} similar object(s)"));
        }
    }

    pub fn apply_pdfium_mutation(&mut self, label: impl Into<String>, new_bytes: Vec<u8>) {
        if self.handle.is_none() && self.cached_pdf_bytes.is_none() {
            return;
        }
        let label = label.into();
        let prev = self
            .cached_pdf_bytes
            .as_ref()
            .map(|b| b.as_ref().clone())
            .or_else(|| self.snapshot_before_mutation());
        if let Some(before) = prev {
            self.history.push(label.clone(), before);
        }

        // Fast path: keep existing handle lightweight & defer full lopdf re-parse until needed.
        // Keep last_page_texture intact so the canvas stays smooth without flashing "Rendering page...".
        self.cached_pdf_bytes = Some(Arc::new(new_bytes));
        self.is_dirty = true;
        self.lopdf_dirty_from_bytes = true;
        self.core_inspection_dirty = true;
        self.fonts_dirty = true;
        self.doc_revision = self.doc_revision.wrapping_add(1);
        let active = self.active_page;
        self.page_revisions.insert(active, self.doc_revision);
        self.page_visual_cache.clear();
        self.textures.clear();
        self.thumb_textures.retain(|&(_, p), _| p != active);
        self.print_state.preview_cache.clear();
        self.render_worker.clear_pending_for_revision(self.doc_revision);

        let keep_primary = self.selected_visual_object_index;
        let keep_set = self.selected_visual_objects.clone();
        self.refresh_visual_layout_only();

        let valid_ids: BTreeSet<usize> = self
            .visual_layout
            .objects
            .iter()
            .map(|o| o.object_index)
            .collect();
        self.selected_visual_objects = keep_set
            .into_iter()
            .filter(|id| valid_ids.contains(id))
            .collect();
        if let Some(idx) = keep_primary.filter(|i| valid_ids.contains(i)) {
            self.selected_visual_object_index = Some(idx);
        } else {
            self.selected_visual_object_index =
                self.selected_visual_objects.iter().next().copied();
        }
        if let Some(proj) = &mut self.project {
            let _ = proj.record_op(&label, serde_json::json!({ "page": self.active_page }));
            if let Some(bytes) = &self.cached_pdf_bytes {
                let _ = proj.save_recovery_snapshot(bytes);
            }
        }
        self.log(label);
    }

    pub fn refresh_visual_layout_only(&mut self) {
        let p = self.active_page;
        if let Some(bytes) = &self.cached_pdf_bytes {
            self.visual_layout = self
                .renderer
                .inspect_page_visual_objects(bytes, p)
                .unwrap_or_default();
            if self.visual_layout.width_pt > 0.0 && self.visual_layout.height_pt > 0.0 {
                self.rendered_page_dimensions
                    .insert(p, (self.visual_layout.width_pt, self.visual_layout.height_pt));
            }
        } else {
            self.visual_layout = PageVisualLayout::default();
        }
        let valid_ids: BTreeSet<usize> = self
            .visual_layout
            .objects
            .iter()
            .map(|o| o.object_index)
            .collect();
        self.selected_visual_objects
            .retain(|id| valid_ids.contains(id));
        if let Some(idx) = self.selected_visual_object_index {
            if !valid_ids.contains(&idx) {
                self.selected_visual_object_index = None;
                self.inline_edit_active = false;
            }
        }
    }

    pub fn refresh_page_inspection(&mut self) {
        self.selected_image_idx = None;
        self.selected_vector_idx = None;
        self.selected_text_idx = None;
        self.selected_link_idx = None;
        if self.handle.is_none() && self.cached_pdf_bytes.is_none() {
            self.page_images.clear();
            self.page_vectors.clear();
            self.page_text_runs.clear();
            self.page_links.clear();
            self.doc_fonts.clear();
            self.metadata = PdfMetadata::default();
            self.visual_layout = PageVisualLayout::default();
            self.selected_visual_object_index = None;
            self.selected_visual_objects.clear();
            return;
        }
        self.core_inspection_dirty = true;
        self.fonts_dirty = true;
        self.refresh_visual_layout_only();
    }

    pub fn set_active_page(&mut self, idx: usize) {
        let count = self.page_count();
        if count == 0 {
            return;
        }
        let clamped = idx.min(count - 1);
        if clamped != self.active_page {
            self.active_page = clamped;
            self.last_page_texture = None;
            self.clear_transient_selection();
            self.measure_anchor_pt = None;
            self.measure_current_pt = None;
            self.missing_glyph_notice = None;
            self.refresh_page_inspection();
        }
    }

    pub fn set_active_page_fast_presentation(&mut self, idx: usize) {
        let count = self.page_count();
        if count == 0 {
            return;
        }
        let clamped = idx.min(count - 1);
        if clamped != self.active_page {
            self.active_page = clamped;
            let rev = self.doc_revision;
            let has_cached = self.textures.keys().any(|&(r, p, _)| r == rev && p == clamped);
            if !has_cached {
                self.last_page_texture = None;
            }
            self.core_inspection_dirty = true;
            self.presentation.cached_links_page = None;
        }
    }

    pub fn toggle_fullscreen(&mut self) {
        self.window_fullscreen = !self.window_fullscreen;
        if self.window_fullscreen {
            self.log("Entered fullscreen mode (F11 to exit)");
        } else {
            self.log("Exited fullscreen mode");
        }
    }

    pub fn start_presentation(&mut self, from_current_page: bool) {
        if self.scanner_state.is_streaming() {
            self.scanner_state.stop_camera();
        }
        if !self.presentation.active {
            let prev_fs = self.window_fullscreen;
            self.presentation.enter(prev_fs);
        }
        self.window_fullscreen = true;
        self.show_guide_modal = false;
        self.ribbon_search_open = false;
        self.presentation.cached_links_page = None;
        if !from_current_page && self.page_count() > 0 {
            self.set_active_page_fast_presentation(0);
        }
        self.log("Started Presentation Mode (Esc to exit, G for slide grid)");
    }

    pub fn exit_presentation(&mut self) {
        if !self.presentation.active {
            return;
        }
        let restore_fs = self.presentation.exit();
        self.window_fullscreen = restore_fs;
        self.refresh_page_inspection();
        self.log("Exited Presentation Mode");
    }

    pub fn real_size_zoom(&self, pixels_per_point: f32) -> f32 {
        let zcfg = &self.theme.active.zoom;
        let ppp = pixels_per_point.max(0.25);
        (self.monitor_physical_ppi / (96.0 * ppp)).clamp(zcfg.min_zoom, zcfg.max_zoom)
    }

    pub fn save_display_prefs(&self) {
        let prefs_path = crate::theme::portable_root().join("display_prefs.json");
        let prefs = DisplayPrefs {
            show_rulers: self.show_rulers,
            ruler_unit: self.ruler_unit,
            monitor_physical_ppi: self.monitor_physical_ppi,
            show_guide_on_startup: self.show_guide_on_startup,
            panel_open_targets: self.panel_open_targets.clone(),
            disabled_mods: self.disabled_mods.clone(),
            start_fullscreen: self.start_fullscreen,
            auto_present_on_open: self.auto_present_on_open,
            presentation_backdrop: self.presentation.backdrop,
            presentation_transition: self.presentation.transition,
        };
        if let Ok(json) = serde_json::to_string_pretty(&prefs) {
            let _ = std::fs::write(prefs_path, json);
        }
    }

    pub fn panel_default_target(&self, panel: PanelId) -> PanelOpenTarget {
        self.panel_open_targets
            .get(&panel)
            .copied()
            .unwrap_or_default()
    }

    pub fn panel_effective_target(&self, panel: PanelId) -> PanelOpenTarget {
        match self.panel_default_target(panel) {
            PanelOpenTarget::DefaultDock => crate::layout::default_dock_target_for(panel),
            other => other,
        }
    }

    pub fn focus_panel(&mut self, panel: PanelId) {
        if panel == PanelId::Find && self.panel_default_target(PanelId::Find) == PanelOpenTarget::DefaultDock {
            self.pending_layout_actions.push(LayoutAction::OpenFindWindow);
            return;
        }
        let target = self.panel_default_target(panel);
        self.pending_layout_actions
            .push(LayoutAction::OpenWithTarget(panel, target));
    }

    pub fn rescan_mods(&mut self) {
        let mods_dir = crate::theme::portable_root().join("mods");
        self.mods = discover_mods(&mods_dir);
        let enabled_mods: Vec<LoadedMod> = self
            .mods
            .iter()
            .filter(|m| !self.disabled_mods.contains(&m.manifest.id))
            .cloned()
            .collect();
        self.theme.refresh_available_themes(&enabled_mods);
        for m in &enabled_mods {
            self.shortcuts
                .merge_mod_shortcuts(&m.manifest.shortcuts, &m.manifest.id);
        }
        self.log(format!(
            "Loaded {} mod(s) ({} enabled) from {}",
            self.mods.len(),
            enabled_mods.len(),
            mods_dir.display()
        ));
    }

    pub fn collect_table_spans_for_page(&mut self, page_index: usize) -> Vec<TableCellSpan> {
        let mut out = Vec::new();
        if let Some(layout) = self.get_or_inspect_page_visual(page_index) {
            for vo in layout.objects {
                if vo.kind == VisualObjectKind::Text {
                    if let Some(txt) = vo.text {
                        if !txt.trim().is_empty() {
                            out.push(TableCellSpan {
                                page_index,
                                text: txt,
                                x_pt: vo.x_pt,
                                y_pt: vo.y_pt,
                                width_pt: vo.width_pt,
                                height_pt: vo.height_pt,
                            });
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            self.ensure_core_synced();
            if let Some(doc) = self.handle.as_ref().and_then(|h| h.doc()) {
                if let Ok(runs) = list_page_text_runs(doc, page_index) {
                    for r in runs {
                        if !r.text.trim().is_empty() {
                            let est_w = (r.text.chars().count() as f64) * r.font_size * 0.52;
                            let est_h = r.font_size.max(8.0);
                            out.push(TableCellSpan {
                                page_index,
                                text: r.text,
                                x_pt: r.x_pt,
                                y_pt: r.y_pt,
                                width_pt: r.est_width_pt.max(est_w),
                                height_pt: est_h,
                            });
                        }
                    }
                }
            }
        }
        out
    }

    pub fn collect_table_rules_for_page(&mut self, page_index: usize) -> Vec<TableRuleSegment> {
        let mut rules = Vec::new();
        self.ensure_core_synced();
        if let Some(doc) = self.handle.as_ref().and_then(|h| h.doc()) {
            if let Ok(vectors) = list_page_vectors(doc, page_index) {
                rules.extend(extract_table_rules_from_vectors(&vectors));
            }
        }
        // Also inspect PDFium paths (catches Form XObjects and stroked boxes not in top-level stream)
        if let Some(layout) = self.get_or_inspect_page_visual(page_index) {
            for vo in layout.objects {
                if vo.kind != VisualObjectKind::Path {
                    continue;
                }
                let w = vo.width_pt.abs();
                let h = vo.height_pt.abs();
                if h <= 3.5 && w >= 8.0 {
                    let y = vo.y_pt + h * 0.5;
                    rules.push(TableRuleSegment {
                        x0: vo.x_pt,
                        y0: y,
                        x1: vo.x_pt + w,
                        y1: y,
                    });
                } else if w <= 3.5 && h >= 6.0 {
                    let x = vo.x_pt + w * 0.5;
                    rules.push(TableRuleSegment {
                        x0: x,
                        y0: vo.y_pt,
                        x1: x,
                        y1: vo.y_pt + h,
                    });
                } else if vo.is_stroked && w >= 10.0 && h >= 8.0 {
                    let x0 = vo.x_pt;
                    let x1 = vo.x_pt + w;
                    let y0 = vo.y_pt;
                    let y1 = vo.y_pt + h;
                    rules.push(TableRuleSegment { x0, y0: y1, x1, y1 });
                    rules.push(TableRuleSegment { x0, y0, x1, y1: y0 });
                    rules.push(TableRuleSegment { x0, y0, x1: x0, y1 });
                    rules.push(TableRuleSegment { x0: x1, y0, x1, y1 });
                }
            }
        }
        rules
    }

    pub fn extract_tables_for_pages(
        &mut self,
        pages: &[usize],
        region_filter: Option<[f64; 4]>,
        explicit_region: bool,
    ) -> usize {
        let mut per_page = Vec::new();
        for &pg in pages {
            let spans = self.collect_table_spans_for_page(pg);
            let rules = self.collect_table_rules_for_page(pg);
            if !spans.is_empty() {
                per_page.push((pg, spans, rules));
            }
        }
        let mut found = extract_tables_from_runs_and_rules(
            &per_page,
            region_filter,
            self.table_merge_multipage,
            explicit_region,
        );
        let added = found.len();
        let outline_count = found
            .iter()
            .filter(|t| t.detection_mode == TableDetectionMode::RuledOutline)
            .count();
        let merge_count: usize = found.iter().map(|t| t.merges.len()).sum();
        for t in &mut found {
            t.id = self.next_table_id;
            self.next_table_id += 1;
        }
        if !found.is_empty() {
            let first_new_idx = self.extracted_tables.len();
            self.extracted_tables.extend(found);
            self.active_table_idx = first_new_idx;
            self.focus_panel(PanelId::Tables);
            self.log(format!(
                "Extracted {added} table(s) ({outline_count} outline-detected, {merge_count} merged cell(s))"
            ));
        } else {
            self.log("No structured table rows detected in selection/page.");
        }
        added
    }

    pub fn extract_formulas_for_page(
        &mut self,
        page_index: usize,
        region_filter: Option<[f64; 4]>,
        explicit_region: bool,
    ) -> usize {
        let mut spans = Vec::new();
        if let Some(layout) = self.get_or_inspect_page_visual(page_index) {
            for vo in layout.objects {
                if vo.kind == VisualObjectKind::Text {
                    if let Some(txt) = vo.text {
                        if !txt.trim().is_empty() {
                            spans.push(FormulaSpan {
                                text: txt,
                                x_pt: vo.x_pt,
                                y_pt: vo.y_pt,
                                width_pt: vo.width_pt,
                                height_pt: vo.height_pt,
                                font_size_pt: vo.font_size_pt.map(|v| v as f64).unwrap_or(11.0),
                            });
                        }
                    }
                }
            }
        }
        if spans.is_empty() {
            self.ensure_core_synced();
            if let Some(doc) = self.handle.as_ref().and_then(|h| h.doc()) {
                if let Ok(runs) = list_page_text_runs(doc, page_index) {
                    for r in runs {
                        spans.push(FormulaSpan {
                            text: r.text,
                            x_pt: r.x_pt,
                            y_pt: r.y_pt,
                            width_pt: r.est_width_pt.max(24.0),
                            height_pt: r.font_size.max(8.0),
                            font_size_pt: r.font_size.max(8.0),
                        });
                    }
                }
            }
        }
        let mut found = extract_formulas_from_spans(page_index, &spans, region_filter, explicit_region);
        let added = found.len();
        for f in &mut found {
            f.id = self.next_formula_id;
            self.next_formula_id += 1;
        }
        if !found.is_empty() {
            let first_new_idx = self.extracted_formulas.len();
            self.extracted_formulas.extend(found);
            self.active_formula_idx = first_new_idx;
            self.focus_panel(PanelId::Formulas);
            self.log(format!("Extracted {added} formula(s)"));
        } else {
            self.log("No math formulas detected in selection/page.");
        }
        added
    }

    pub fn open_find_panel(&mut self) {
        self.pending_layout_actions
            .push(LayoutAction::OpenFindWindow);
    }

    pub fn pop_out_panel(&mut self, panel: PanelId) {
        self.pending_layout_actions.push(LayoutAction::PopOut(panel));
    }

    pub fn dock_back_panel(&mut self, panel: PanelId) {
        self.pending_layout_actions
            .push(LayoutAction::DockBack(panel));
    }

    pub fn dock_toolbar_to_edge(&mut self, edge: ToolbarEdge) {
        self.pending_layout_actions
            .push(LayoutAction::DockToolbarEdge(edge));
    }

    pub fn is_panel_visible(&self, panel: PanelId) -> bool {
        self.visible_panels_snapshot.contains(&panel)
    }

    pub fn add_measure_segment(&mut self, start_pt: (f64, f64), end_pt: (f64, f64)) -> u64 {
        let id = self.next_measure_id;
        self.next_measure_id += 1;
        let page_index = self.active_page;
        let label = format!("M{id}");
        self.measure_segments.push(MeasureSegment {
            id,
            page_index,
            label,
            start_pt,
            end_pt,
        });
        self.selected_measure_id = Some(id);
        id
    }

    pub fn align_selected_measurement_to_object(&mut self, edge: AlignEdge) -> bool {
        let Some(mid) = self.selected_measure_id else {
            return false;
        };
        let Some([ox, oy, ow, oh]) = self.selection_union_bounds_pt() else {
            return false;
        };
        let active_pg = self.active_page;
        let Some(seg) = self
            .measure_segments
            .iter_mut()
            .find(|s| s.id == mid && s.page_index == active_pg)
        else {
            return false;
        };
        let ep = self.measure_align_endpoint;
        let apply_x = |pt: &mut (f64, f64), x: f64| {
            pt.0 = x;
        };
        let apply_y = |pt: &mut (f64, f64), y: f64| {
            pt.1 = y;
        };
        match edge {
            AlignEdge::Left => {
                if matches!(ep, MeasureEndpoint::Start | MeasureEndpoint::Both) {
                    apply_x(&mut seg.start_pt, ox);
                }
                if matches!(ep, MeasureEndpoint::End | MeasureEndpoint::Both) {
                    apply_x(&mut seg.end_pt, ox);
                }
            }
            AlignEdge::Right => {
                if matches!(ep, MeasureEndpoint::Start | MeasureEndpoint::Both) {
                    apply_x(&mut seg.start_pt, ox + ow);
                }
                if matches!(ep, MeasureEndpoint::End | MeasureEndpoint::Both) {
                    apply_x(&mut seg.end_pt, ox + ow);
                }
            }
            AlignEdge::CenterH => {
                let cx = ox + ow * 0.5;
                if matches!(ep, MeasureEndpoint::Start | MeasureEndpoint::Both) {
                    apply_x(&mut seg.start_pt, cx);
                }
                if matches!(ep, MeasureEndpoint::End | MeasureEndpoint::Both) {
                    apply_x(&mut seg.end_pt, cx);
                }
            }
            AlignEdge::Bottom => {
                if matches!(ep, MeasureEndpoint::Start | MeasureEndpoint::Both) {
                    apply_y(&mut seg.start_pt, oy);
                }
                if matches!(ep, MeasureEndpoint::End | MeasureEndpoint::Both) {
                    apply_y(&mut seg.end_pt, oy);
                }
            }
            AlignEdge::Top => {
                if matches!(ep, MeasureEndpoint::Start | MeasureEndpoint::Both) {
                    apply_y(&mut seg.start_pt, oy + oh);
                }
                if matches!(ep, MeasureEndpoint::End | MeasureEndpoint::Both) {
                    apply_y(&mut seg.end_pt, oy + oh);
                }
            }
            AlignEdge::CenterV => {
                let cy = oy + oh * 0.5;
                if matches!(ep, MeasureEndpoint::Start | MeasureEndpoint::Both) {
                    apply_y(&mut seg.start_pt, cy);
                }
                if matches!(ep, MeasureEndpoint::End | MeasureEndpoint::Both) {
                    apply_y(&mut seg.end_pt, cy);
                }
            }
        }
        true
    }

    pub fn poll_render_worker(&mut self, ctx: &egui::Context) {
        for output in self.render_worker.poll_results() {
            let expected_rev = if output.is_thumbnail {
                self.page_revision(output.key.page_index)
            } else {
                self.doc_revision
            };
            if output.key.doc_revision != expected_rev {
                continue;
            }
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [output.frame.width as usize, output.frame.height as usize],
                &output.frame.rgba,
            );
            if output.is_thumbnail {
                let tex = ctx.load_texture(
                    format!("thumb_{}_{}", output.key.doc_revision, output.key.page_index),
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                self.thumb_textures
                    .insert((output.key.doc_revision, output.key.page_index), tex);
                self.render_cache.insert_thumb(
                    output.key.doc_revision,
                    output.key.page_index,
                    output.frame,
                );
            } else {
                let tex = ctx.load_texture(
                    format!(
                        "page_{}_{}_{}",
                        output.key.doc_revision, output.key.page_index, output.key.zoom_pct
                    ),
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                if output.key.page_index == self.active_page {
                    self.last_page_texture = Some((output.key.page_index, tex.clone()));
                }
                self.textures.insert(
                    (output.key.doc_revision, output.key.page_index, output.key.zoom_pct),
                    tex,
                );
                self.render_cache.insert_tile(output.key, output.frame);
            }
        }
    }

    pub fn potential_file_size_bytes(&self) -> Option<u64> {
        self.cached_pdf_bytes
            .as_ref()
            .map(|b| b.len() as u64)
            .or_else(|| self.handle.as_ref().map(|h| h.file_size() as u64))
    }

    pub fn raw_revision_source_bytes(&self) -> Option<Vec<u8>> {
        self.handle
            .as_ref()
            .map(|h| h.as_bytes().to_vec())
            .or_else(|| self.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()))
    }

    pub fn refresh_ocr_languages(&mut self) {
        let detected = available_ocr_languages();
        for l in detected {
            if !self.ocr_languages.contains(&l) {
                self.ocr_languages.push(l);
            }
        }
        self.log(format!(
            "Detected OCR languages: {}",
            self.ocr_languages.join(", ")
        ));
    }

    pub fn rename_active_file(&mut self, new_name: &str) {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return;
        }
        let Some(old_path) = self.active_file_path() else {
            self.sync_tab_title_from_path(trimmed.to_string());
            self.filename_draft = trimmed.to_string();
            return;
        };
        let Some(parent) = old_path.parent() else {
            return;
        };
        let new_path = parent.join(trimmed);
        if new_path == old_path {
            return;
        }
        let backup_bytes = self.latest_pdf_bytes();
        // Release Windows mmap read handle before renaming
        self.handle = None;
        match std::fs::rename(&old_path, &new_path) {
            Ok(()) => {
                match PdfDocumentHandle::open_mmap(&new_path) {
                    Ok(mut h) => {
                        let _ = h.ensure_loaded_doc();
                        h.refresh_pages();
                        self.handle = Some(h);
                    }
                    Err(_) => {
                        if let Some(bytes) = backup_bytes {
                            if let Ok(mut h) = PdfDocumentHandle::from_bytes(bytes, Some(new_path.clone())) {
                                let _ = h.ensure_loaded_doc();
                                h.refresh_pages();
                                self.handle = Some(h);
                            }
                        }
                    }
                }
                self.disk_file_size_bytes = std::fs::metadata(&new_path).map(|m| m.len()).ok();
                self.sync_tab_title_from_path(trimmed.to_string());
                self.filename_draft = trimmed.to_string();
                self.core_inspection_dirty = true;
                self.log(format!("Renamed file to {}", new_path.display()));
            }
            Err(e) => {
                if let Some(bytes) = backup_bytes {
                    if let Ok(mut h) = PdfDocumentHandle::from_bytes(bytes, Some(old_path)) {
                        let _ = h.ensure_loaded_doc();
                        h.refresh_pages();
                        self.handle = Some(h);
                    }
                }
                self.log(format!("Rename failed: {e}"));
            }
        }
    }

    pub fn start_ocr_scan(&mut self, pages: Vec<usize>, crop_rect_pt: Option<[f64; 4]>) {
        self.start_ocr_scan_with_mode(pages, crop_rect_pt, self.ocr_mode);
    }

    pub fn start_ocr_scan_with_mode(
        &mut self,
        pages: Vec<usize>,
        crop_rect_pt: Option<[f64; 4]>,
        mode: OcrMode,
    ) {
        if self.ocr_in_progress || pages.is_empty() {
            return;
        }
        let Some(start_bytes) = self.latest_pdf_bytes() else {
            return;
        };
        self.ocr_mode = mode;
        self.ensure_panel_inspection_synced(true);
        let hint_fonts: Vec<String> = self.doc_fonts.iter().map(|f| f.clean_name.clone()).collect();
        let sys_fonts = self.theme.system_font_families.clone();
        let renderer = Arc::clone(&self.renderer);
        let lang = if self.ocr_selected_lang.eq_ignore_ascii_case("Auto") {
            None
        } else {
            Some(self.ocr_selected_lang.clone())
        };
        let opts = OcrOptions {
            mode,
            language: lang,
            dpi: self.ocr_dpi,
            replace_background: self.ocr_replace_background,
            crop_rect_pt,
            mimic_scan_appearance: self.ocr_mimic_scan,
            generate_vector_font: mode == OcrMode::GenerateVectorFont || self.ocr_generate_font,
            preferred_font_family: None,
            system_font_candidates: sys_fonts,
            custom_font_ttf: None,
        };

        let (tx, rx) = std::sync::mpsc::channel();
        self.ocr_rx = Some(rx);
        self.ocr_in_progress = true;
        self.log(format!("Starting OCR scan ({:?}) on {} page(s)...", mode, pages.len()));

        std::thread::spawn(move || {
            let mut cur_bytes = start_bytes;
            let mut total_blocks = 0usize;
            let mut lang_used = String::new();
            let mut suggested_fonts: Vec<String> = Vec::new();
            let mut generated_font_ttf: Option<Vec<u8>> = None;
            let mut generated_font_chars: Vec<char> = Vec::new();
            let mut generated_atlas: Option<ScannedGlyphAtlas> = None;
            let mut atlas_fields: Vec<OcrAtlasFieldMeta> = Vec::new();
            for &pi in &pages {
                let mut page_opts = opts.clone();
                if pages.len() > 1 {
                    page_opts.crop_rect_pt = None;
                }
                match renderer.ocr_scan_and_apply(&cur_bytes, pi, &page_opts, &hint_fonts) {
                    Ok((next_bytes, rep)) => {
                        total_blocks += rep.blocks.len();
                        lang_used = rep.language_used;
                        for sf in rep.suggested_fonts {
                            if !suggested_fonts.contains(&sf) {
                                suggested_fonts.push(sf);
                            }
                        }
                        if generated_font_ttf.is_none() && rep.generated_font_ttf.is_some() {
                            generated_font_ttf = rep.generated_font_ttf;
                            generated_font_chars = rep.generated_font_chars;
                        }
                        if generated_atlas.is_none() && rep.generated_atlas.is_some() {
                            generated_atlas = rep.generated_atlas;
                        }
                        atlas_fields.extend(rep.atlas_fields);
                        if !rep.blocks.is_empty() {
                            cur_bytes = next_bytes;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(OcrAsyncResult {
                            pages,
                            mode,
                            updated_bytes: None,
                            block_count: total_blocks,
                            lang_used,
                            summary: format!("OCR failed on page {}: {e}", pi + 1),
                            error: Some(e.to_string()),
                            suggested_fonts,
                            generated_font_ttf,
                            generated_font_chars,
                            generated_atlas,
                            atlas_fields,
                        });
                        return;
                    }
                }
            }
            let summary = if total_blocks == 0 {
                format!("OCR finished ({}): no readable text found.", lang_used)
            } else {
                format!(
                    "OCR arranged {} editable text block(s) across {} page(s) [lang: {}]",
                    total_blocks,
                    pages.len(),
                    lang_used
                )
            };
            let _ = tx.send(OcrAsyncResult {
                pages,
                mode,
                updated_bytes: (total_blocks > 0).then_some(cur_bytes),
                block_count: total_blocks,
                lang_used,
                summary,
                error: None,
                suggested_fonts,
                generated_font_ttf,
                generated_font_chars,
                generated_atlas,
                atlas_fields,
            });
        });
    }

    pub fn poll_ocr_worker(&mut self) {
        let Some(rx) = &self.ocr_rx else {
            return;
        };
        let Ok(res) = rx.try_recv() else {
            return;
        };
        self.ocr_rx = None;
        self.ocr_in_progress = false;
        self.ocr_last_summary = Some(res.summary.clone());
        if !res.suggested_fonts.is_empty() {
            self.ocr_suggested_fonts = res.suggested_fonts;
        }
        let first_pg = res.pages.first().copied().unwrap_or(self.active_page);
        if let Some(ttf) = res.generated_font_ttf.clone() {
            let asset_id = self.next_font_asset_id;
            self.next_font_asset_id += 1;
            let from_vectors = !self.page_vectors.is_empty() && res.mode == OcrMode::GenerateVectorFont;
            let chars = if res.generated_font_chars.is_empty() {
                crate::theme::extract_sfnt_codepoints(&ttf, 0)
            } else {
                res.generated_font_chars.clone()
            };
            self.generated_vector_fonts.push(GeneratedVectorFont {
                id: asset_id,
                name: format!("ScannedVector-P{}-#{asset_id}", first_pg + 1),
                ttf_bytes: ttf,
                chars,
                source_page: first_pg,
                from_vectors,
            });
            self.ocr_generated_ttf = res.generated_font_ttf;
            self.ocr_generated_chars = res.generated_font_chars;
        }
        if let Some(mut atlas) = res.generated_atlas {
            let atlas_id = self.next_font_asset_id;
            self.next_font_asset_id += 1;
            atlas.id = atlas_id;
            atlas.name = format!("ScannedAtlas-P{}-#{atlas_id}", first_pg + 1);
            for fm in res.atlas_fields {
                self.atlas_fields.push(AtlasTextField {
                    page_index: first_pg,
                    image_object_index: fm.text_image_obj_idx,
                    rect_pt: [fm.x_pt, fm.y_pt, fm.width_pt, fm.height_pt],
                    atlas_id,
                    text: fm.text,
                    font_size_pt: fm.font_size_pt as f64,
                });
            }
            self.glyph_atlases.push(atlas);
        }
        if let Some(err) = res.error {
            self.log(format!("OCR error: {err}"));
            return;
        }
        if let Some(new_bytes) = res.updated_bytes {
            let is_multi_page = res.pages.len() > 1;
            let page_count_before = self.page_count();
            self.apply_pdfium_mutation(res.summary.clone(), new_bytes);
            if is_multi_page {
                // Ensure thumbnails across all scanned pages refresh cleanly
                for p in 0..page_count_before {
                    self.page_revisions.insert(p, self.doc_revision);
                }
                self.thumb_textures.clear();
            }
            self.active_tool = ActiveTool::Select;
        } else {
            self.log(res.summary);
        }
    }

    pub fn start_box_ocr(&mut self, page_index: usize, crop_rect_pt: [f64; 4]) {
        if self.box_ocr_in_progress {
            return;
        }
        let Some(pdf_bytes) = self.latest_pdf_bytes() else {
            return;
        };
        let renderer = Arc::clone(&self.renderer);
        let dpi = self.ocr_dpi;
        let lang = if self.ocr_selected_lang.eq_ignore_ascii_case("Auto") {
            None
        } else {
            Some(self.ocr_selected_lang.clone())
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.box_ocr_rx = Some(rx);
        self.box_ocr_in_progress = true;
        self.box_ocr_selected_words.clear();
        self.log("Running Box OCR on selected region...");
        std::thread::spawn(move || {
            let res = renderer
                .ocr_box_preview(&pdf_bytes, page_index, crop_rect_pt, dpi, lang.as_deref())
                .map_err(|e| e.to_string());
            let _ = tx.send(res);
        });
    }

    pub fn poll_box_ocr_worker(&mut self) {
        let Some(rx) = &self.box_ocr_rx else {
            return;
        };
        let Ok(res) = rx.try_recv() else {
            return;
        };
        self.box_ocr_rx = None;
        self.box_ocr_in_progress = false;
        match res {
            Ok(box_res) => {
                let n = box_res.words.len();
                self.box_ocr_selected_words.clear();
                self.box_ocr_result = Some(box_res);
                self.log(format!("Box OCR detected {n} word(s). Click words to select & copy."));
            }
            Err(e) => {
                self.log(format!("Box OCR error: {e}"));
            }
        }
    }
}

/// Compute aspect-ratio preserving PDF placement from image dimensions so images are never stretched.
pub fn fit_image_placement(
    img_bytes: &[u8],
    x_pt: f64,
    y_pt: f64,
    max_dim_pt: f64,
    center_on_xy: bool,
) -> ImagePlacement {
    let dims = image::ImageReader::new(std::io::Cursor::new(img_bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .or_else(|| {
            image::load_from_memory(img_bytes)
                .ok()
                .map(|img| (img.width(), img.height()))
        });
    let (w_pt, h_pt) = if let Some((w_px, h_px)) = dims
        && w_px > 0
        && h_px > 0
    {
        let wf = w_px as f64;
        let hf = h_px as f64;
        let scale = max_dim_pt / wf.max(hf);
        ((wf * scale).max(12.0), (hf * scale).max(12.0))
    } else {
        (max_dim_pt, max_dim_pt * 0.75)
    };
    let px = if center_on_xy { x_pt - w_pt * 0.5 } else { x_pt };
    let py = if center_on_xy {
        (y_pt - h_pt * 0.5).max(0.0)
    } else {
        y_pt
    };
    ImagePlacement {
        x_pt: px,
        y_pt: py,
        width_pt: w_pt,
        height_pt: h_pt,
        rotation_deg: 0.0,
    }
}

pub fn format_byte_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruler_unit_conversions_and_real_scale_zoom_are_exact() {
        assert!((RulerUnit::Mm.from_pt(72.0) - 25.4).abs() < 1e-6);
        assert!((RulerUnit::Cm.from_pt(72.0) - 2.54).abs() < 1e-6);
        assert!((RulerUnit::In.from_pt(72.0) - 1.0).abs() < 1e-6);
        assert!((RulerUnit::Pt.from_pt(72.0) - 72.0).abs() < 1e-6);
        assert!((RulerUnit::Px.from_pt(72.0) - 96.0).abs() < 1e-6);

        let mut st = AppState::new(None, None);
        st.monitor_physical_ppi = 144.0;
        let zoom = st.real_size_zoom(1.5);
        assert!((zoom - 1.0).abs() < 1e-4, "expected 1.0 zoom at 144 ppi / 1.5x, got {zoom}");
    }

    #[test]
    fn fit_image_placement_preserves_aspect_ratio() {
        use image::{ImageEncoder, RgbaImage};
        let img = RgbaImage::new(200, 50);
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(std::io::Cursor::new(&mut png))
            .write_image(&img.into_raw(), 200, 50, image::ColorType::Rgba8.into())
            .unwrap();
        let placement = fit_image_placement(&png, 100.0, 200.0, 160.0, false);
        assert!((placement.width_pt - 160.0).abs() < 1e-3);
        assert!((placement.height_pt - 40.0).abs() < 1e-3);
        assert!((placement.x_pt - 100.0).abs() < 1e-3);
        assert!((placement.y_pt - 200.0).abs() < 1e-3);
    }

    #[test]
    fn align_selected_measurement_snaps_endpoints_to_object() {
        let mut st = AppState::new(None, None);
        st.visual_layout.objects.push(VisualPageObject {
            object_index: 0,
            kind: VisualObjectKind::Path,
            x_pt: 100.0,
            y_pt: 200.0,
            width_pt: 50.0,
            height_pt: 80.0,
            text: None,
            font_name: None,
            font_size_pt: None,
            visible: true,
            has_embedded_font: false,
            fill_rgba: None,
            stroke_rgba: None,
            stroke_width_pt: 1.0,
            is_filled: false,
            is_stroked: true,
            rotation_deg: 0.0,
            image_signature: None,
        });
        st.set_single_visual_selection(Some(0));
        let mid = st.add_measure_segment((10.0, 20.0), (30.0, 40.0));
        assert_eq!(st.selected_measure_id, Some(mid));

        st.measure_align_endpoint = MeasureEndpoint::Start;
        assert!(st.align_selected_measurement_to_object(AlignEdge::Left));
        assert!((st.measure_segments[0].start_pt.0 - 100.0).abs() < 1e-6);

        st.measure_align_endpoint = MeasureEndpoint::End;
        assert!(st.align_selected_measurement_to_object(AlignEdge::Top));
        assert!((st.measure_segments[0].end_pt.1 - 280.0).abs() < 1e-6);

        st.measure_align_endpoint = MeasureEndpoint::Both;
        assert!(st.align_selected_measurement_to_object(AlignEdge::CenterH));
        assert!((st.measure_segments[0].start_pt.0 - 125.0).abs() < 1e-6);
        assert!((st.measure_segments[0].end_pt.0 - 125.0).abs() < 1e-6);
    }

    #[test]
    fn open_find_panel_defaults_floating_until_user_docks() {
        let mut layout = WorkspaceLayout::preset_default();
        assert!(!layout.is_visible(PanelId::Find));
        layout.open_find_panel();
        assert!(layout.is_popped_out(PanelId::Find));
        assert!(layout.dock_state.find_tab(&PanelId::Find).is_none());

        layout.dock_back(PanelId::Find);
        assert!(layout.find_docked_by_user);
        assert!(!layout.is_popped_out(PanelId::Find));
        assert!(layout.dock_state.find_tab(&PanelId::Find).is_some());

        layout.open_find_panel();
        assert!(!layout.is_popped_out(PanelId::Find));
        assert!(layout.dock_state.find_tab(&PanelId::Find).is_some());
    }

    #[test]
    fn extract_sfnt_codepoints_reads_synthesized_cmap() {
        let mut samples = std::collections::BTreeMap::new();
        samples.insert(
            'A',
            pede_ef_render::BinaryGlyph {
                width: 8,
                height: 8,
                mask: vec![true; 64],
                descent_ratio: 0.0,
            },
        );
        samples.insert(
            'Z',
            pede_ef_render::BinaryGlyph {
                width: 8,
                height: 8,
                mask: vec![true; 64],
                descent_ratio: 0.0,
            },
        );
        let synth = pede_ef_render::generate_scanned_glyph_ttf(&samples, "TestFont").unwrap();
        let chars = crate::theme::extract_sfnt_codepoints(&synth.ttf_bytes, 0);
        assert!(chars.contains(&'A'));
        assert!(chars.contains(&'Z'));
    }

    #[test]
    fn multi_page_selection_tracks_and_clears_across_pages() {
        let mut st = AppState::new(None, None);
        st.select_on_page(0, 2);
        st.select_on_page(0, 5);
        st.select_on_page(1, 1);
        assert_eq!(st.total_selected_count(), 3);
        assert!(st.selected_visual_objects.contains(&2));
        assert!(st.selected_visual_objects.contains(&5));
        assert_eq!(st.multi_page_selection.get(&1).map(|s| s.len()), Some(1));

        st.clear_transient_selection();
        assert_eq!(st.total_selected_count(), 0);
        assert!(st.multi_page_selection.is_empty());
    }
}
