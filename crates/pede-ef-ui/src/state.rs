use crate::layout::WorkspaceLayout;
use crate::print::PrintDialogState;
use crate::theme::ThemeManager;
use eframe::egui;
use pede_ef_core::ops::export::{save_document_to_bytes, ExportMode};
use pede_ef_core::ops::fonts::PdfFontInfo;
use pede_ef_core::ops::fs_props::{
    format_unix_local, read_os_file_properties, OsFileProperties,
};
use pede_ef_core::ops::images::{add_image_to_page, ImagePlacement, PdfImageInfo};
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
use pede_ef_core::ops::text::{add_text_box, TextAlign, TextBoxSpec, TextRunInfo};
use pede_ef_core::ops::vectors::PdfVectorObject;
use pede_ef_core::ops::watermark::WatermarkAnchor;
use pede_ef_core::{atomic_write, EditHistory, PdfDocumentHandle, SafeProject};
use pede_ef_plugin_api::{discover_mods, LoadedMod, PanelId};
use pede_ef_render::{
    available_ocr_languages, HybridRenderer, OcrOptions, PageVisualLayout, RenderCache,
    RenderWorker, ShapeKind, VisualObjectKind, VisualPageObject,
};
use std::collections::{BTreeSet, HashMap};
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
        }
    }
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
    pub updated_bytes: Option<Vec<u8>>,
    pub block_count: usize,
    pub lang_used: String,
    pub summary: String,
    pub error: Option<String>,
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
    pub shape_draw_start_pdf: Option<(f64, f64)>,
    pub shape_draw_curr_pdf: Option<(f64, f64)>,

    pub link_uri_draft: String,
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

    // OCR state
    pub ocr_languages: Vec<String>,
    pub ocr_selected_lang: String,
    pub ocr_dpi: u32,
    pub ocr_replace_background: bool,
    pub ocr_in_progress: bool,
    pub ocr_last_summary: Option<String>,
    pub ocr_rx: Option<Receiver<OcrAsyncResult>>,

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

    // UI / Themes / Mods / Logs
    pub theme: ThemeManager,
    pub layout: WorkspaceLayout,
    pub mods: Vec<LoadedMod>,
    pub logs: Vec<String>,
    pub status_message: String,
    pub cache_budget_mb: usize,
}

impl AppState {
    pub fn new(initial_file: Option<&Path>, initial_theme: Option<&Path>) -> Self {
        let root = crate::theme::portable_root();
        let mods = discover_mods(&root.join("mods"));
        let theme = ThemeManager::new(initial_theme, &mods);
        let zoom = theme.active.zoom.default_zoom;
        let renderer = Arc::new(HybridRenderer::new());
        let render_worker = RenderWorker::spawn(Arc::clone(&renderer));
        let layout = WorkspaceLayout::load_or_default(&root.join("workspace_layout.json"));
        let ocr_langs = vec!["Auto".to_string(), "en-US".to_string()];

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
            shape_draw_start_pdf: None,
            shape_draw_curr_pdf: None,
            link_uri_draft: "https://".into(),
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
            ocr_languages: ocr_langs,
            ocr_selected_lang: "Auto".into(),
            ocr_dpi: 240,
            ocr_replace_background: true,
            ocr_in_progress: false,
            ocr_last_summary: None,
            ocr_rx: None,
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
            theme,
            layout,
            mods,
            logs: vec![pdfium_status.clone()],
            status_message: pdfium_status,
            cache_budget_mb: 256,
        };

        if let Some(p) = initial_file {
            state.open_path(p);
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
    }

    pub fn set_single_visual_selection(&mut self, obj_idx: Option<usize>) {
        self.selected_visual_objects.clear();
        self.selected_visual_object_index = obj_idx;
        if let Some(i) = obj_idx {
            self.selected_visual_objects.insert(i);
        }
    }

    pub fn toggle_visual_selection(&mut self, obj_idx: usize) {
        if self.selected_visual_objects.contains(&obj_idx) {
            self.selected_visual_objects.remove(&obj_idx);
            if self.selected_visual_object_index == Some(obj_idx) {
                self.selected_visual_object_index =
                    self.selected_visual_objects.iter().next_back().copied();
            }
        } else {
            self.selected_visual_objects.insert(obj_idx);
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
            return;
        }
        let Some([_, _, w, h]) = self.selection_union_bounds_pt() else {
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
        self.log(format!("Copied to Clipboard tab: {label}"));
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
                let aspect = width_px.max(1) as f64 / height_px.max(1) as f64;
                let w_pt = 160.0;
                let h_pt = (w_pt / aspect).clamp(24.0, 420.0);
                if let Some(doc) = self.handle.as_mut().and_then(|h| h.doc_mut()) {
                    if add_image_to_page(
                        doc,
                        page,
                        &bytes,
                        ImagePlacement {
                            x_pt: px,
                            y_pt: py,
                            width_pt: w_pt,
                            height_pt: h_pt,
                            rotation_deg: 0.0,
                        },
                    )
                    .is_ok()
                    {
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
            self.missing_glyph_notice = None;
            self.refresh_page_inspection();
        }
    }

    pub fn focus_panel(&mut self, panel: PanelId) {
        self.layout.focus_or_open(panel);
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
        if self.ocr_in_progress || pages.is_empty() {
            return;
        }
        let Some(start_bytes) = self.latest_pdf_bytes() else {
            return;
        };
        self.ensure_panel_inspection_synced(true);
        let hint_fonts: Vec<String> = self.doc_fonts.iter().map(|f| f.clean_name.clone()).collect();
        let renderer = Arc::clone(&self.renderer);
        let lang = if self.ocr_selected_lang.eq_ignore_ascii_case("Auto") {
            None
        } else {
            Some(self.ocr_selected_lang.clone())
        };
        let opts = OcrOptions {
            language: lang,
            dpi: self.ocr_dpi,
            replace_background: self.ocr_replace_background,
            crop_rect_pt,
        };

        let (tx, rx) = std::sync::mpsc::channel();
        self.ocr_rx = Some(rx);
        self.ocr_in_progress = true;
        self.log(format!("Starting OCR scan on {} page(s)...", pages.len()));

        std::thread::spawn(move || {
            let mut cur_bytes = start_bytes;
            let mut total_blocks = 0usize;
            let mut lang_used = String::new();
            for &pi in &pages {
                let mut page_opts = opts.clone();
                if pages.len() > 1 {
                    page_opts.crop_rect_pt = None;
                }
                match renderer.ocr_scan_and_apply(&cur_bytes, pi, &page_opts, &hint_fonts) {
                    Ok((next_bytes, rep)) => {
                        total_blocks += rep.blocks.len();
                        lang_used = rep.language_used;
                        if !rep.blocks.is_empty() {
                            cur_bytes = next_bytes;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(OcrAsyncResult {
                            pages,
                            updated_bytes: None,
                            block_count: total_blocks,
                            lang_used,
                            summary: format!("OCR failed on page {}: {e}", pi + 1),
                            error: Some(e.to_string()),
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
                updated_bytes: (total_blocks > 0).then_some(cur_bytes),
                block_count: total_blocks,
                lang_used,
                summary,
                error: None,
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
