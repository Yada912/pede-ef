use crate::branding::show_full_logo;
use crate::canvas::{apply_layer_order_action, apply_object_transform};
use crate::icons::{draw_icon, IconKind};
use crate::state::{ActiveTool, AppState, MultiViewSplit, PageLayoutMode, SelectMode};
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_plugin_api::PanelId;
use pede_ef_render::{AlignEdge, LayerOrderOp, ObjectTransform, OcrMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchCommandId {
    ToolSelect,
    ModeBoxSelect,
    ModeLassoSelect,
    ToolPan,
    ToolEditText,
    ToolAddTextBox,
    ToolAddShape,
    ToolPlaceImage,
    ToolSelectVector,
    ToolAddLink,
    ToolSign,
    ToolMeasure,
    ToolBoxOcr,
    ToolBoxCodeScan,
    ToolBoxTableExtract,
    ToolBoxFormulaExtract,
    OcrApproxFont,
    OcrVectorFont,
    OcrCroppedAtlas,
    ScanQrBarcode,
    AlignLeft,
    AlignCenterH,
    AlignRight,
    AlignTop,
    AlignCenterV,
    AlignBottom,
    FlipH,
    FlipV,
    BringForward,
    SendBackward,
    BringFront,
    SendBack,
    SelectAllObjects,
    DuplicateSelection,
    Undo,
    Redo,
    ZoomReset,
    RealScaleZoom,
    ToggleFullscreen,
    PresentFromStart,
    PresentFromCurrent,
    ToggleRulers,
    CalibrateScreen,
    LayoutSingle,
    LayoutVertical,
    LayoutHorizontal,
    LayoutGrid,
    SplitSingle,
    SplitSideBySide,
    SplitTopBottom,
    SplitQuad,
    FileOpen,
    NewBlankPdf,
    NewTab,
    SaveModal,
    SaveInPlace,
    CombinePdfs,
    WatermarkModal,
    PrintModal,
    FindReplace,
    FocusPages,
    FocusInspector,
    FocusObjects,
    FocusMeasurements,
    FocusLayers,
    FocusFonts,
    FocusLinks,
    FocusSign,
    FocusMetadata,
    FocusClipboard,
    FocusHistory,
    FocusConsole,
    FocusSettings,
    FocusMcp,
    FocusTables,
    FocusFormulas,
    FocusCodes,
    FocusScanner,
    FocusShortcuts,
    OpenUserGuide,
    OpenAbout,
}

#[derive(Debug, Clone, Copy)]
pub struct SearchCommandSpec {
    pub id: SearchCommandId,
    pub label: &'static str,
    pub category: &'static str,
    pub shortcut: &'static str,
    pub description: &'static str,
    pub requires_doc: bool,
}

pub const SEARCH_COMMANDS: &[SearchCommandSpec] = &[
    SearchCommandSpec {
        id: SearchCommandId::ToolSelect,
        label: "Select Tool",
        category: "Tools",
        shortcut: "V",
        description: "Select, move, resize, rotate, or double-click text to edit",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ModeBoxSelect,
        label: "Box Marquee Selection",
        category: "Tools",
        shortcut: "",
        description: "Drag a rectangle from anywhere on canvas or margins to select objects",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ModeLassoSelect,
        label: "Lasso Freeform Selection",
        category: "Tools",
        shortcut: "",
        description: "Draw a freeform loop to select intersecting objects",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolPan,
        label: "Pan Canvas",
        category: "Tools",
        shortcut: "H",
        description: "Drag to pan around zoomed pages",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolEditText,
        label: "Edit Text Tool",
        category: "Tools",
        shortcut: "T",
        description: "Click existing PDF text to edit it in its original font",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolAddTextBox,
        label: "Add Text Box",
        category: "Tools",
        shortcut: "B",
        description: "Click on a page to place a new styled text box",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolAddShape,
        label: "Insert Vector Shape",
        category: "Tools",
        shortcut: "R",
        description: "Draw rectangles, ellipses, stars, lines, arrows, and polygons",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolPlaceImage,
        label: "Place Image Tool",
        category: "Tools",
        shortcut: "I",
        description: "Click a page to place a loaded image preserving aspect ratio",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolSelectVector,
        label: "Vector & SVG Path Tool",
        category: "Tools",
        shortcut: "",
        description: "Select vector graphics to recolor, copy, or export to SVG",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolAddLink,
        label: "Embed Hyperlink on Selection",
        category: "Tools",
        shortcut: "K",
        description: "Attach a clickable web URL or page jump to selected objects",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolSign,
        label: "Signature Tool",
        category: "Tools",
        shortcut: "S",
        description: "Draw or type a signature and place it on the page",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolMeasure,
        label: "Distance Measure Tool",
        category: "Measure",
        shortcut: "M",
        description: "Measure point-to-point distances in mm/cm/in/pt and px (Shift snaps 45°)",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolBoxOcr,
        label: "Box OCR (Region Text Capture)",
        category: "OCR",
        shortcut: "",
        description: "Drag a box over any area to read text without changing the PDF, then box-select or click words to copy",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::OcrApproxFont,
        label: "OCR: Approximate Font",
        category: "OCR",
        shortcut: "",
        description: "Recognize text on the current page and match the closest font and ink appearance",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::OcrVectorFont,
        label: "OCR: Generate Vector Font",
        category: "OCR",
        shortcut: "",
        description: "Recognize text and synthesize a .ttf font from vector outlines or scanned glyph contours",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::OcrCroppedAtlas,
        label: "OCR: Cropped Scan Glyphs",
        category: "OCR",
        shortcut: "",
        description: "Clone surrounding paper background and crop individual scanned letters for authentic edits",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ScanQrBarcode,
        label: "Scan QR Code / Barcode",
        category: "Tools",
        shortcut: "",
        description: "Decode QR codes and 1D/2D barcodes from the selected image or region",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::AlignLeft,
        label: "Align Left",
        category: "Align",
        shortcut: "Alt+A",
        description: "Align selected objects (or active measurement endpoint) to the left edge",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::AlignCenterH,
        label: "Align Horizontal Center",
        category: "Align",
        shortcut: "Alt+H",
        description: "Align selected objects (or active measurement endpoint) horizontally centered",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::AlignRight,
        label: "Align Right",
        category: "Align",
        shortcut: "Alt+D",
        description: "Align selected objects (or active measurement endpoint) to the right edge",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::AlignTop,
        label: "Align Top",
        category: "Align",
        shortcut: "Alt+W",
        description: "Align selected objects (or active measurement endpoint) to the top edge",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::AlignCenterV,
        label: "Align Vertical Center",
        category: "Align",
        shortcut: "Alt+V",
        description: "Align selected objects (or active measurement endpoint) vertically centered",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::AlignBottom,
        label: "Align Bottom",
        category: "Align",
        shortcut: "Alt+S",
        description: "Align selected objects (or active measurement endpoint) to the bottom edge",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::FlipH,
        label: "Flip Horizontal",
        category: "Transform",
        shortcut: "Shift+H",
        description: "Mirror selected object(s) horizontally",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::FlipV,
        label: "Flip Vertical",
        category: "Transform",
        shortcut: "Shift+V",
        description: "Mirror selected object(s) vertically",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::BringForward,
        label: "Bring Layer Forward",
        category: "Layers",
        shortcut: "Ctrl+]",
        description: "Move selected object one step closer to front",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::SendBackward,
        label: "Send Layer Backward",
        category: "Layers",
        shortcut: "Ctrl+[",
        description: "Move selected object one step closer to back",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::BringFront,
        label: "Bring Layer to Front",
        category: "Layers",
        shortcut: "]",
        description: "Move selected object to the top Z-order layer",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::SendBack,
        label: "Send Layer to Back",
        category: "Layers",
        shortcut: "[",
        description: "Move selected object to the bottom Z-order layer",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::SelectAllObjects,
        label: "Select All Page Objects",
        category: "Selection",
        shortcut: "Ctrl+A",
        description: "Select all non-background objects on the active page",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::DuplicateSelection,
        label: "Duplicate Selection",
        category: "Edit",
        shortcut: "Ctrl+D",
        description: "Clone selected objects in place with slight offset",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::Undo,
        label: "Undo",
        category: "Edit",
        shortcut: "Ctrl+Z",
        description: "Revert the previous document mutation",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::Redo,
        label: "Redo",
        category: "Edit",
        shortcut: "Ctrl+Y",
        description: "Re-apply an undone mutation",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ZoomReset,
        label: "Reset Zoom (100%)",
        category: "View",
        shortcut: "Shift+1",
        description: "Reset document zoom to 100% and center view",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::RealScaleZoom,
        label: "1:1 Real Physical Screen Scale",
        category: "View",
        shortcut: "",
        description: "Scale zoom so 1 cm on screen equals 1 physical cm",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToggleRulers,
        label: "Toggle 4-Edge Rulers",
        category: "View",
        shortcut: "",
        description: "Show or hide calibrated rulers around all document views",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::CalibrateScreen,
        label: "Calibrate Monitor PPI",
        category: "View",
        shortcut: "",
        description: "Open visual 50 mm bar to calibrate exact physical screen DPI",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::LayoutSingle,
        label: "Page Layout: Single Page",
        category: "Layout",
        shortcut: "",
        description: "Display one page per canvas view",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::LayoutVertical,
        label: "Page Layout: Vertical Column",
        category: "Layout",
        shortcut: "",
        description: "Arrange pages continuously downwards without stretching",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::LayoutHorizontal,
        label: "Page Layout: Horizontal Strip",
        category: "Layout",
        shortcut: "",
        description: "Arrange pages sideways across the canvas",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::LayoutGrid,
        label: "Page Layout: Custom Grid",
        category: "Layout",
        shortcut: "",
        description: "Arrange pages in a multi-column grid (right-click Grid icon to customize columns & tiling)",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::SplitSingle,
        label: "Views: Single View",
        category: "Layout",
        shortcut: "",
        description: "Use a single full document viewport",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::SplitSideBySide,
        label: "Views: Side-by-Side Split",
        category: "Layout",
        shortcut: "",
        description: "Show 2 independent resizable document views side-by-side",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::SplitTopBottom,
        label: "Views: Top & Bottom Split",
        category: "Layout",
        shortcut: "",
        description: "Show 2 independent resizable document views stacked vertically",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::SplitQuad,
        label: "Views: 4-Pane Quad Split",
        category: "Layout",
        shortcut: "",
        description: "Show 4 independent resizable document views simultaneously",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FileOpen,
        label: "Open PDF...",
        category: "File",
        shortcut: "Ctrl+O",
        description: "Browse and open a PDF document in a new tab",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::NewBlankPdf,
        label: "New Blank PDF",
        category: "File",
        shortcut: "",
        description: "Create a fresh empty US Letter PDF document",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::NewTab,
        label: "New Workspace Tab",
        category: "File",
        shortcut: "",
        description: "Open a new workspace tab",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::SaveModal,
        label: "Save / Export Document...",
        category: "File",
        shortcut: "Ctrl+S",
        description: "Save in place, save as a new copy and switch, or export incrementally/repacked",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::SaveInPlace,
        label: "Save Changes to Current File",
        category: "File",
        shortcut: "",
        description: "Write edits directly to the active file on disk",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::CombinePdfs,
        label: "Combine / Merge PDFs & Images",
        category: "File",
        shortcut: "",
        description: "Combine multiple PDFs, open tabs, and images with custom page ranges and live preview",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::WatermarkModal,
        label: "Add Customizable Watermark...",
        category: "File",
        shortcut: "",
        description: "Apply tiled or positioned text/image watermarks across pages",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::PrintModal,
        label: "Print & N-Up Preview...",
        category: "File",
        shortcut: "Ctrl+P",
        description: "Configure paper margins, N-up spacing grids, duplex flipping, and print preview",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::FindReplace,
        label: "Find & Replace",
        category: "Panels",
        shortcut: "Ctrl+F",
        description: "Search and replace text, fonts, colors, images, or vectors across pages",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusPages,
        label: "Open Pages Panel",
        category: "Panels",
        shortcut: "",
        description: "Reorder, rotate, resize, export, and drag pages into views",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusInspector,
        label: "Open Inspector Panel",
        category: "Panels",
        shortcut: "",
        description: "Edit object bounds, style, fonts, scanned glyph fields, and OCR options",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusObjects,
        label: "Open Objects Panel",
        category: "Panels",
        shortcut: "",
        description: "List images and vector paths on the active page",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusMeasurements,
        label: "Open Measurements Panel",
        category: "Panels",
        shortcut: "",
        description: "View, copy, delete, jump to, or align distance measurements to objects",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusLayers,
        label: "Open Layers Panel",
        category: "Panels",
        shortcut: "",
        description: "Reorder page objects front-to-back and inspect Z-order positions",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusFonts,
        label: "Open Font Viewer",
        category: "Panels",
        shortcut: "",
        description: "Browse document, scanned, and system fonts with page usage and glyph maps",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusLinks,
        label: "Open Links Panel",
        category: "Panels",
        shortcut: "",
        description: "Inspect and edit hyperlinks embedded in the active page",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusSign,
        label: "Open Signature Panel",
        category: "Panels",
        shortcut: "",
        description: "Create drawn or typed signatures and manage signature metadata",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusMetadata,
        label: "Open Metadata & Versions Panel",
        category: "Panels",
        shortcut: "",
        description: "Edit PDF metadata, timestamps, attributes, signatures, and inspect %%EOF revisions",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusClipboard,
        label: "Open Clipboard Panel",
        category: "Panels",
        shortcut: "",
        description: "Drag, manage, and re-paste stored PDF selections and external items",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusHistory,
        label: "Open Edit History Panel",
        category: "Panels",
        shortcut: "",
        description: "Review undo/redo edit snapshots",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusConsole,
        label: "Open Console Panel",
        category: "Panels",
        shortcut: "",
        description: "View activity logs, cache usage, and copy MCP configuration",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusSettings,
        label: "Open Settings & Themes",
        category: "Panels",
        shortcut: "",
        description: "Customize JSON themes, fonts, rulers, startup guide preference, and cache budget",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusMcp,
        label: "Open MCP Server Guide",
        category: "Panels",
        shortcut: "",
        description: "Test MCP connectivity and explore all 49 external AI agent tools",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolBoxCodeScan,
        label: "Box Scan QR / Barcode",
        category: "Tools",
        shortcut: "",
        description: "Drag a box over any QR code or barcode on the page to scan and decode it",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolBoxTableExtract,
        label: "Box Extract Table / Spreadsheet",
        category: "Tools",
        shortcut: "",
        description: "Drag a box over a table to extract editable spreadsheet rows & export CSV/XLSX",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToolBoxFormulaExtract,
        label: "Box Extract Math Formula",
        category: "Tools",
        shortcut: "",
        description: "Drag a box over a mathematical formula to edit and export in LaTeX/MathML/Unicode/SVG",
        requires_doc: true,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusTables,
        label: "Open Tables & Sheets Panel",
        category: "Panels",
        shortcut: "",
        description: "Manage extracted multi-page tables and export CSV, TSV, Markdown, HTML, JSON, XLSX",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusFormulas,
        label: "Open Formulas Panel",
        category: "Panels",
        shortcut: "",
        description: "Edit mathematical formulas and convert between LaTeX, MathML, Unicode, AsciiMath, Typst & SVG",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusCodes,
        label: "Open QR & Barcodes Panel",
        category: "Panels",
        shortcut: "",
        description: "Decode or generate QR, Aztec, DataMatrix, PDF417, EAN, UPC, Code128, and 1D/2D barcodes",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusScanner,
        label: "Open Webcam PDF Scanner",
        category: "Panels",
        shortcut: "",
        description: "Scan physical documents from webcam or photos with auto-crop, magic filters, batch queue, and OCR",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::FocusShortcuts,
        label: "Open Keyboard Shortcuts Panel",
        category: "Panels",
        shortcut: "",
        description: "Customize built-in keybindings and add custom command shortcuts",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::ToggleFullscreen,
        label: "Toggle Fullscreen",
        category: "View",
        shortcut: "F11",
        description: "Switch the application window between fullscreen and normal mode",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::PresentFromStart,
        label: "Present from Slide 1",
        category: "View",
        shortcut: "F5",
        description: "Enter fullscreen Presentation (Slideshow) mode starting at page 1",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::PresentFromCurrent,
        label: "Present from Current Slide",
        category: "View",
        shortcut: "Shift+F5",
        description: "Enter fullscreen Presentation (Slideshow) mode from the active page",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::OpenUserGuide,
        label: "Open User Guide & Examples",
        category: "Help",
        shortcut: "",
        description: "Show full software guide with workflow examples and shortcuts",
        requires_doc: false,
    },
    SearchCommandSpec {
        id: SearchCommandId::OpenAbout,
        label: "About pede-ef",
        category: "Help",
        shortcut: "",
        description: "View application version, license, logo, and portable folder path",
        requires_doc: false,
    },
];

pub fn filter_search_commands(query: &str) -> Vec<&'static SearchCommandSpec> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if terms.is_empty() {
        return SEARCH_COMMANDS.iter().collect();
    }
    SEARCH_COMMANDS
        .iter()
        .filter(|c| {
            let hay = format!(
                "{} {} {} {}",
                c.label.to_ascii_lowercase(),
                c.category.to_ascii_lowercase(),
                c.shortcut.to_ascii_lowercase(),
                c.description.to_ascii_lowercase()
            );
            terms.iter().all(|t| hay.contains(t))
        })
        .collect()
}

pub fn execute_search_command(id: SearchCommandId, state: &mut AppState, ctx: &egui::Context) {
    match id {
        SearchCommandId::ToolSelect => state.active_tool = ActiveTool::Select,
        SearchCommandId::ModeBoxSelect => {
            state.active_tool = ActiveTool::Select;
            state.select_mode = SelectMode::Box;
        }
        SearchCommandId::ModeLassoSelect => {
            state.active_tool = ActiveTool::Select;
            state.select_mode = SelectMode::Lasso;
        }
        SearchCommandId::ToolPan => state.active_tool = ActiveTool::Pan,
        SearchCommandId::ToolEditText => state.active_tool = ActiveTool::EditText,
        SearchCommandId::ToolAddTextBox => state.active_tool = ActiveTool::AddTextBox,
        SearchCommandId::ToolAddShape => {
            state.active_tool = ActiveTool::AddShape;
            state.show_shapes_tray = true;
        }
        SearchCommandId::ToolPlaceImage => state.active_tool = ActiveTool::PlaceImage,
        SearchCommandId::ToolSelectVector => state.active_tool = ActiveTool::SelectVector,
        SearchCommandId::ToolAddLink => crate::app::open_add_link_for_selection(state),
        SearchCommandId::ToolSign => state.active_tool = ActiveTool::Sign,
        SearchCommandId::ToolMeasure => state.active_tool = ActiveTool::Measure,
        SearchCommandId::ToolBoxOcr => state.active_tool = ActiveTool::BoxOcr,
        SearchCommandId::ToolBoxCodeScan => state.active_tool = ActiveTool::BoxCodeScan,
        SearchCommandId::ToolBoxTableExtract => state.active_tool = ActiveTool::BoxTableExtract,
        SearchCommandId::ToolBoxFormulaExtract => state.active_tool = ActiveTool::BoxFormulaExtract,
        SearchCommandId::OcrApproxFont => {
            state.start_ocr_scan_with_mode(vec![state.active_page], None, OcrMode::ApproximateFont);
        }
        SearchCommandId::OcrVectorFont => {
            state.start_ocr_scan_with_mode(vec![state.active_page], None, OcrMode::GenerateVectorFont);
        }
        SearchCommandId::OcrCroppedAtlas => {
            state.start_ocr_scan_with_mode(vec![state.active_page], None, OcrMode::CroppedGlyphAtlas);
        }
        SearchCommandId::ScanQrBarcode => state.active_tool = ActiveTool::BoxCodeScan,
        SearchCommandId::AlignLeft => align_or_object(state, AlignEdge::Left, "Align Left"),
        SearchCommandId::AlignCenterH => align_or_object(state, AlignEdge::CenterH, "Align Center H"),
        SearchCommandId::AlignRight => align_or_object(state, AlignEdge::Right, "Align Right"),
        SearchCommandId::AlignTop => align_or_object(state, AlignEdge::Top, "Align Top"),
        SearchCommandId::AlignCenterV => align_or_object(state, AlignEdge::CenterV, "Align Center V"),
        SearchCommandId::AlignBottom => align_or_object(state, AlignEdge::Bottom, "Align Bottom"),
        SearchCommandId::FlipH => apply_object_transform(state, ObjectTransform::FlipHorizontal, "Flip Horizontal"),
        SearchCommandId::FlipV => apply_object_transform(state, ObjectTransform::FlipVertical, "Flip Vertical"),
        SearchCommandId::BringForward => apply_layer_order_action(state, LayerOrderOp::BringForward, "Bring Forward"),
        SearchCommandId::SendBackward => apply_layer_order_action(state, LayerOrderOp::SendBackward, "Send Backward"),
        SearchCommandId::BringFront => apply_layer_order_action(state, LayerOrderOp::BringToFront, "Bring to Front"),
        SearchCommandId::SendBack => apply_layer_order_action(state, LayerOrderOp::SendToBack, "Send to Back"),
        SearchCommandId::SelectAllObjects => {
            let pw = state.visual_layout.width_pt;
            let ph = state.visual_layout.height_pt;
            state.selected_visual_objects = state
                .visual_layout
                .objects
                .iter()
                .filter(|o| o.width_pt < pw * 0.96 || o.height_pt < ph * 0.96)
                .map(|o| o.object_index)
                .collect();
            state.selected_visual_object_index = state.selected_visual_objects.iter().next_back().copied();
        }
        SearchCommandId::DuplicateSelection => state.duplicate_selection(),
        SearchCommandId::Undo => state.undo(),
        SearchCommandId::Redo => state.redo(),
        SearchCommandId::ZoomReset => {
            state.zoom = 1.0;
            state.pan_offset = egui::Vec2::ZERO;
        }
        SearchCommandId::RealScaleZoom => {
            let rz = state.real_size_zoom(ctx.pixels_per_point());
            state.zoom = rz;
            state.last_zoom_change_time = Some(std::time::Instant::now());
            state.log(format!("Set 1:1 physical scale ({:.1}%)", rz * 100.0));
        }
        SearchCommandId::ToggleFullscreen => state.toggle_fullscreen(),
        SearchCommandId::PresentFromStart => state.start_presentation(false),
        SearchCommandId::PresentFromCurrent => state.start_presentation(true),
        SearchCommandId::ToggleRulers => {
            state.show_rulers = !state.show_rulers;
            state.save_display_prefs();
        }
        SearchCommandId::CalibrateScreen => state.show_calibrate_modal = true,
        SearchCommandId::LayoutSingle => state.doc_layout_mode = PageLayoutMode::Single,
        SearchCommandId::LayoutVertical => state.doc_layout_mode = PageLayoutMode::Vertical,
        SearchCommandId::LayoutHorizontal => state.doc_layout_mode = PageLayoutMode::Horizontal,
        SearchCommandId::LayoutGrid => state.doc_layout_mode = PageLayoutMode::Grid,
        SearchCommandId::SplitSingle => state.multi_view_split = MultiViewSplit::Single,
        SearchCommandId::SplitSideBySide => state.multi_view_split = MultiViewSplit::SideBySide,
        SearchCommandId::SplitTopBottom => state.multi_view_split = MultiViewSplit::TopBottom,
        SearchCommandId::SplitQuad => state.multi_view_split = MultiViewSplit::Quad,
        SearchCommandId::FileOpen => {
            if let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                state.open_path_in_new_tab(&p);
            }
        }
        SearchCommandId::NewBlankPdf => state.new_blank_pdf(),
        SearchCommandId::NewTab => {
            state.new_empty_tab();
        }
        SearchCommandId::SaveModal => state.show_save_modal = true,
        SearchCommandId::SaveInPlace => state.save_in_place(),
        SearchCommandId::CombinePdfs => state.show_merge_modal = true,
        SearchCommandId::WatermarkModal => state.show_watermark_modal = true,
        SearchCommandId::PrintModal => {
            state.print_state.refresh_printers();
            state.show_print_modal = true;
        }
        SearchCommandId::FindReplace => state.open_find_panel(),
        SearchCommandId::FocusPages => state.focus_panel(PanelId::Pages),
        SearchCommandId::FocusInspector => state.focus_panel(PanelId::Inspector),
        SearchCommandId::FocusObjects => state.focus_panel(PanelId::Objects),
        SearchCommandId::FocusMeasurements => state.focus_panel(PanelId::Measurements),
        SearchCommandId::FocusLayers => state.focus_panel(PanelId::Layers),
        SearchCommandId::FocusFonts => state.focus_panel(PanelId::Fonts),
        SearchCommandId::FocusLinks => state.focus_panel(PanelId::Links),
        SearchCommandId::FocusSign => state.focus_panel(PanelId::Sign),
        SearchCommandId::FocusMetadata => state.focus_panel(PanelId::Metadata),
        SearchCommandId::FocusClipboard => state.focus_panel(PanelId::Clipboard),
        SearchCommandId::FocusHistory => state.focus_panel(PanelId::History),
        SearchCommandId::FocusConsole => state.focus_panel(PanelId::Console),
        SearchCommandId::FocusSettings => state.focus_panel(PanelId::Settings),
        SearchCommandId::FocusMcp => state.focus_panel(PanelId::Mcp),
        SearchCommandId::FocusTables => state.focus_panel(PanelId::Tables),
        SearchCommandId::FocusFormulas => state.focus_panel(PanelId::Formulas),
        SearchCommandId::FocusCodes => state.focus_panel(PanelId::Codes),
        SearchCommandId::FocusScanner => state.focus_panel(PanelId::Scanner),
        SearchCommandId::FocusShortcuts => state.focus_panel(PanelId::Shortcuts),
        SearchCommandId::OpenUserGuide => state.show_guide_modal = true,
        SearchCommandId::OpenAbout => state.show_about_modal = true,
    }
}

/// Dispatch a command identifier from a custom shortcut, mod hook, or workflow pipeline.
pub fn execute_command_id(state: &mut AppState, cmd_id: &str) {
    if let Some(rest) = cmd_id.strip_prefix("mod:") {
        if let Some((mid, aid)) = rest.split_once(':') {
            if let Some(steps) = state
                .mods
                .iter()
                .find(|m| m.manifest.id == mid)
                .and_then(|m| m.manifest.actions.iter().find(|a| a.id == aid))
                .map(|a| a.steps.clone())
            {
                for step in steps {
                    execute_command_id(state, &step);
                }
            }
        }
        return;
    }

    match cmd_id.trim() {
        "focus_tables" | "FocusTables" => state.focus_panel(PanelId::Tables),
        "focus_formulas" | "FocusFormulas" => state.focus_panel(PanelId::Formulas),
        "focus_codes" | "FocusCodes" => state.focus_panel(PanelId::Codes),
        "focus_scanner" | "FocusScanner" => state.focus_panel(PanelId::Scanner),
        "focus_shortcuts" | "FocusShortcuts" => state.focus_panel(PanelId::Shortcuts),
        "focus_pages" | "FocusPages" => state.focus_panel(PanelId::Pages),
        "focus_inspector" | "FocusInspector" => state.focus_panel(PanelId::Inspector),
        "focus_objects" | "FocusObjects" => state.focus_panel(PanelId::Objects),
        "focus_layers" | "FocusLayers" => state.focus_panel(PanelId::Layers),
        "focus_fonts" | "FocusFonts" => state.focus_panel(PanelId::Fonts),
        "focus_measurements" | "FocusMeasurements" => state.focus_panel(PanelId::Measurements),
        "focus_settings" | "FocusSettings" => state.focus_panel(PanelId::Settings),
        "focus_mcp" | "FocusMcp" => state.focus_panel(PanelId::Mcp),
        "tool_box_table" | "ToolBoxTableExtract" => state.active_tool = ActiveTool::BoxTableExtract,
        "tool_box_formula" | "ToolBoxFormulaExtract" => state.active_tool = ActiveTool::BoxFormulaExtract,
        "tool_box_code" | "ToolBoxCodeScan" => state.active_tool = ActiveTool::BoxCodeScan,
        "tool_box_ocr" | "ToolBoxOcr" => state.active_tool = ActiveTool::BoxOcr,
        "tool_select" | "ToolSelect" => state.active_tool = ActiveTool::Select,
        "tool_pan" | "ToolPan" => state.active_tool = ActiveTool::Pan,
        "tool_measure" | "ToolMeasure" => state.active_tool = ActiveTool::Measure,
        "toggle_fullscreen" | "ToggleFullscreen" => state.toggle_fullscreen(),
        "present_start" | "PresentFromStart" => state.start_presentation(false),
        "present_current" | "PresentFromCurrent" => state.start_presentation(true),
        other => {
            if let Some(spec) = SEARCH_COMMANDS.iter().find(|s| format!("{:?}", s.id) == other) {
                match spec.id {
                    SearchCommandId::RealScaleZoom => {
                        state.zoom = state.real_size_zoom(1.0);
                    }
                    _ => {
                        // Reuse non-context command arms via a dummy headless branch when no Context is held
                        execute_search_command_headless(spec.id, state);
                    }
                }
            }
        }
    }
}

fn execute_search_command_headless(id: SearchCommandId, state: &mut AppState) {
    match id {
        SearchCommandId::ToolSelect => state.active_tool = ActiveTool::Select,
        SearchCommandId::ToolPan => state.active_tool = ActiveTool::Pan,
        SearchCommandId::ToolEditText => state.active_tool = ActiveTool::EditText,
        SearchCommandId::ToolAddTextBox => state.active_tool = ActiveTool::AddTextBox,
        SearchCommandId::ToolAddShape => state.active_tool = ActiveTool::AddShape,
        SearchCommandId::ToolPlaceImage => state.active_tool = ActiveTool::PlaceImage,
        SearchCommandId::ToolSelectVector => state.active_tool = ActiveTool::SelectVector,
        SearchCommandId::ToolSign => state.active_tool = ActiveTool::Sign,
        SearchCommandId::ToolMeasure => state.active_tool = ActiveTool::Measure,
        SearchCommandId::ToolBoxOcr => state.active_tool = ActiveTool::BoxOcr,
        SearchCommandId::ToolBoxCodeScan => state.active_tool = ActiveTool::BoxCodeScan,
        SearchCommandId::ToolBoxTableExtract => state.active_tool = ActiveTool::BoxTableExtract,
        SearchCommandId::ToolBoxFormulaExtract => state.active_tool = ActiveTool::BoxFormulaExtract,
        SearchCommandId::DuplicateSelection => state.duplicate_selection(),
        SearchCommandId::Undo => state.undo(),
        SearchCommandId::Redo => state.redo(),
        SearchCommandId::FindReplace => state.open_find_panel(),
        SearchCommandId::CombinePdfs => state.show_merge_modal = true,
        SearchCommandId::WatermarkModal => state.show_watermark_modal = true,
        SearchCommandId::OpenUserGuide => state.show_guide_modal = true,
        SearchCommandId::OpenAbout => state.show_about_modal = true,
        SearchCommandId::FocusTables => state.focus_panel(PanelId::Tables),
        SearchCommandId::FocusFormulas => state.focus_panel(PanelId::Formulas),
        SearchCommandId::FocusCodes => state.focus_panel(PanelId::Codes),
        SearchCommandId::FocusScanner => state.focus_panel(PanelId::Scanner),
        SearchCommandId::FocusShortcuts => state.focus_panel(PanelId::Shortcuts),
        SearchCommandId::FocusSettings => state.focus_panel(PanelId::Settings),
        SearchCommandId::ToggleFullscreen => state.toggle_fullscreen(),
        SearchCommandId::PresentFromStart => state.start_presentation(false),
        SearchCommandId::PresentFromCurrent => state.start_presentation(true),
        _ => {}
    }
}

fn align_or_object(state: &mut AppState, edge: AlignEdge, label: &str) {
    if state.selected_measure_id.is_some()
        && !state.active_selected_indices().is_empty()
        && state.align_selected_measurement_to_object(edge)
    {
        state.log(format!("Aligned measurement ({label})"));
    } else {
        apply_object_transform(state, ObjectTransform::Align(edge), label);
    }
}

pub fn show_ribbon_search(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let has_doc = state.handle.is_some();

    let (ic_r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    draw_icon(ui.painter(), ic_r, IconKind::Search, accent);

    let te_resp = ui.add(
        egui::TextEdit::singleline(&mut state.ribbon_search_query)
            .desired_width(205.0)
            .hint_text("Search tools & actions... (Ctrl+K)"),
    );
    if state.ribbon_search_focus_req {
        te_resp.request_focus();
        state.ribbon_search_focus_req = false;
        state.ribbon_search_open = true;
    }
    if te_resp.gained_focus() || te_resp.changed() {
        state.ribbon_search_open = true;
        state.ribbon_search_selected_idx = 0;
    }
    if !state.ribbon_search_query.is_empty()
        && crate::icons::danger_icon_button(
            ui,
            crate::icons::IconKind::Close,
            18.0,
            "Clear command search",
        )
        .clicked()
    {
        state.ribbon_search_query.clear();
        state.ribbon_search_selected_idx = 0;
    }

    if !state.ribbon_search_open {
        return;
    }

    let matches = filter_search_commands(&state.ribbon_search_query);
    let shown_count = matches.len().min(14);
    if shown_count > 0 && state.ribbon_search_selected_idx >= shown_count {
        state.ribbon_search_selected_idx = shown_count - 1;
    }

    let (down, up, enter, esc) = ui.ctx().input(|i| {
        (
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if esc {
        state.ribbon_search_open = false;
        te_resp.surrender_focus();
        return;
    }
    if down && shown_count > 0 {
        state.ribbon_search_selected_idx = (state.ribbon_search_selected_idx + 1) % shown_count;
    }
    if up && shown_count > 0 {
        state.ribbon_search_selected_idx =
            (state.ribbon_search_selected_idx + shown_count - 1) % shown_count;
    }
    if enter && shown_count > 0 {
        let cmd = matches[state.ribbon_search_selected_idx];
        if !cmd.requires_doc || has_doc {
            execute_search_command(cmd.id, state, ui.ctx());
            state.ribbon_search_open = false;
            te_resp.surrender_focus();
            return;
        }
    }

    let mut chosen: Option<SearchCommandId> = None;
    let popup_pos = egui::pos2(te_resp.rect.left() - 18.0, te_resp.rect.bottom() + 4.0);
    let area_resp = egui::Area::new(egui::Id::unique("ribbon_cmd_search_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(popup_pos)
        .show(ui.ctx(), |ui| {
            let bg = to_color32(&state.theme.active.colors.panel_bg);
            let border = to_color32(&state.theme.active.colors.border);
            egui::Frame::NONE
                .fill(bg)
                .stroke(egui::Stroke::new(1.2, border))
                .corner_radius(5.0)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.set_width(390.0);
                    ui.horizontal(|ui| {
                        ui.small(format!("{} command(s)", matches.len()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Close").clicked() {
                                state.ribbon_search_open = false;
                            }
                        });
                    });
                    ui.separator();
                    if matches.is_empty() {
                        ui.weak("No matching tools or commands.");
                        return;
                    }
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for (i, cmd) in matches.iter().take(36).enumerate() {
                                let enabled = !cmd.requires_doc || has_doc;
                                let selected = i == state.ribbon_search_selected_idx;
                                let text = if cmd.shortcut.is_empty() {
                                    format!("[{}] {}", cmd.category, cmd.label)
                                } else {
                                    format!("[{}] {}  ({})", cmd.category, cmd.label, cmd.shortcut)
                                };
                                let resp = ui
                                    .add_enabled(enabled, egui::Button::selectable(selected, text))
                                    .on_hover_text(cmd.description);
                                if resp.clicked() {
                                    chosen = Some(cmd.id);
                                }
                            }
                        });
                });
        })
        .response;

    if let Some(cmd_id) = chosen {
        execute_search_command(cmd_id, state, ui.ctx());
        state.ribbon_search_open = false;
        te_resp.surrender_focus();
    } else if !te_resp.has_focus()
        && ui.ctx().input(|i| i.pointer.any_pressed())
        && let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos())
        && !te_resp.rect.contains(pos)
        && !area_resp.rect.contains(pos)
    {
        state.ribbon_search_open = false;
    }
}

struct GuideSection {
    title: &'static str,
    summary: &'static str,
    actions: &'static [(&'static str, &'static str)],
    example_title: &'static str,
    example_steps: &'static [&'static str],
}

const GUIDE_SECTIONS: &[GuideSection] = &[
    GuideSection {
        title: "1. Files, Tabs & Safe Work",
        summary: "Open gigabyte-scale PDFs lazily, work across multiple tabs, and save safely without unintended overwrites.",
        actions: &[
            ("Open / Drag PDF", "Drop PDFs onto any tab or use Ctrl+O to inspect huge files via memory mapping."),
            ("Workspace Tabs", "Click '+' to add a tab, double-click a tab title to rename, or drag tabs directly into Combine PDF."),
            (".pedeef Safe Projects", "Saves non-destructive edit history and recovery snapshots in a portable folder."),
            ("Save Options", "Save to Current File or Save as New Copy & Switch immediately onto a duplicated PDF; choose Incremental or Clean Repack export."),
        ],
        example_title: "Example: Non-destructive workflow on an important contract",
        example_steps: &[
            "1. Open the contract PDF (Ctrl+O or drag it onto the start canvas).",
            "2. Edit text or signatures freely — all edits remain reversible in the History panel.",
            "3. Press Ctrl+Shift+S to Save as New Copy & Switch, leaving the original untouched on disk.",
        ],
    },
    GuideSection {
        title: "2. Selection, Transforms & Layers",
        summary: "Select single or multiple page elements, resize proportionally or freely, align edges, and control Z-order.",
        actions: &[
            ("Box & Lasso Select", "Drag from the grey canvas margin or inside the page; hold Shift to multi-select."),
            ("Corner Resize & Rotate", "Drag edge/corner handles or hover just outside corners to rotate; Shift locks angle/aspect."),
            ("Align Shortcuts", "Alt+W (Top), Alt+S (Bottom), Alt+A (Left), Alt+D (Right), Alt+H (Center H), Alt+V (Center V)."),
            ("Inspector Math Fields", "Type expressions like 595/2 or +24 directly into X, Y, W, H, and Rot boxes."),
            ("Layers Panel", "Drag layer rows or press ] / [ / Ctrl+] / Ctrl+[ to adjust object Z-order without losing object colors."),
            ("Universal Clipboard", "Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Shift+V (paste in place), plus drag reusable items from Clipboard panel."),
        ],
        example_title: "Example: Centering and evenly layering a badge",
        example_steps: &[
            "1. Select a shape or image on the canvas.",
            "2. Press Alt+H and Alt+V to center it cleanly on the page.",
            "3. Press Ctrl+] or Ctrl+[ in the Layers panel to stack it above or below text.",
        ],
    },
    GuideSection {
        title: "3. Text, Grouped Fonts & Font Viewer",
        summary: "Edit existing PDF text in its original font, switch fonts across document/scanned/system families, and inspect glyphs.",
        actions: &[
            ("Inline Text Edit", "Double-click text in Select mode or click with Edit Text (T) to modify wording while preserving font size & style."),
            ("Grouped Font Picker", "Choose from Document Fonts, Scanned & Generated Fonts, or Machine Fonts with expandable style weights."),
            ("Font Viewer Panel", "Inspect font properties, click Page pills to jump where a font appears, preview live specimens, and copy glyphs."),
            ("Extract Embedded Fonts", "Export complete embedded fonts to .ttf/.otf or build a searcher handoff template."),
        ],
        example_title: "Example: Auditing where a font is used and copying special glyphs",
        example_steps: &[
            "1. Open the Fonts panel (Font Viewer) from View/Panels or the ribbon search bar.",
            "2. Pick any Document or Machine font to see its styles and specimen preview.",
            "3. Click a 'Page N' chip to jump directly to where the font is used, or click any glyph tile to copy its Unicode character.",
        ],
    },
    GuideSection {
        title: "4. OCR & Scanned Document Editing",
        summary: "Three specialized OCR modes on the Document bar plus quick region capture via Box OCR.",
        actions: &[
            ("Approximate Font", "Detects scanned words and arranges editable text using the closest installed font and scan ink appearance."),
            ("Generate Vector Font", "Extracts vector path outlines (when outlined as vectors) or traces raster scans into a .ttf font while falling back safely for rare symbols."),
            ("Cropped Scan Glyphs", "Erases old text using interpolated paper cloning, lifts clean original text pixels, and composes future edits from cropped scanned glyphs."),
            ("Box OCR (Region Capture)", "Drag a box over an image/table, then drag a marquee box or click/double-click words to copy without modifying the PDF."),
        ],
        example_title: "Example: Changing a number or name inside a scanned form while keeping the scan look",
        example_steps: &[
            "1. Open OCR menu on the Document bar and select 'Cropped Scan Glyphs'.",
            "2. Once scanning completes, click any scanned text field on the page.",
            "3. In Inspector -> 'Scanned Glyph Atlas Text Editor', type the updated text and click 'Apply with Scanned Glyphs'.",
        ],
    },
    GuideSection {
        title: "5. Shapes, Images, SVG, Links & Codes",
        summary: "Insert colored vector primitives, import crisp SVGs, manage raw images, embed hyperlinks, sign PDFs, and decode barcodes.",
        actions: &[
            ("11 Vector Shapes", "Draw Rectangles, Rounded Rects, Ellipses, Triangles, Diamonds, Pentagons, Hexagons, Stars, Lines, and Arrows."),
            ("Raw Image Extraction", "Extract original untouched streams, transparent PNGs, or white-background PNGs."),
            ("SVG Import & Export", "Drop or import .svg files as native vector paths, or export any PDF vector object to .svg."),
            ("Links & Signatures", "Select any object/text/SVG and press K to attach a hyperlink; use Sign (S) for drawn or typed signatures."),
            ("QR & Barcode Scan", "Select an image/region and right-click -> Scan QR / Barcode to decode URLs or payloads."),
        ],
        example_title: "Example: Attaching a clickable link to a logo image",
        example_steps: &[
            "1. Drag an image file onto the Canvas to place it at true aspect ratio.",
            "2. With the image selected, click 'Add Link' on the Tools panel (or press K).",
            "3. Enter the destination URL or page number and confirm.",
        ],
    },
    GuideSection {
        title: "6. Layouts, Multi-View, Rulers & Measure",
        summary: "Inspect multiple pages at once with customizable layouts, resizable split views, rulers, 1:1 physical scale, and aligned measurements.",
        actions: &[
            ("Page Layouts", "Switch between Single, Vertical, Horizontal, or Grid; right-click Grid to change columns, Row/Col tiling order, and gap."),
            ("Resizable Split Views", "Choose Side-by-Side, Top-Bottom, or Quad views and drag the divider bars to resize panes."),
            ("Drag Page into View", "Drag any page thumbnail card from Pages directly onto any active or split Document view."),
            ("Rulers & 1:1 Scale", "Toggle 4-edge rulers across all views; click 1:1 Real (or Calibrate in Settings) so 1 cm on screen = 1 real cm."),
            ("Measurements Panel", "Measure point-to-point distance (M), copy values, jump across pages, and align Start/End/Both points to selected objects (Alt+W/A/S/D/H/V)."),
        ],
        example_title: "Example: Comparing page 2 against page 12 while measuring header margins",
        example_steps: &[
            "1. Click 'Side-by-Side' in the Document view bar and drag View 2's splitter to your preferred width.",
            "2. Drag Page 12 from the Pages panel onto View 2.",
            "3. Activate Measure (M) to click two points, then select the measurement in the Measurements panel and align it cleanly to a page header.",
        ],
    },
    GuideSection {
        title: "7. Pages, Combine PDFs, Watermarks & Print",
        summary: "Manage multi-page documents visually, merge inputs in any order, stamp tiled watermarks, and preview N-up duplex printing.",
        actions: &[
            ("Pages Panel", "Drag thumbnails to reorder; right-click for Rotate, Portrait/Landscape, Custom Paper Resize, Extract PDF, or Export as 7 image formats."),
            ("Combine / Merge PDF", "Drag open tabs or files/images into the Combine list, specify custom page ranges (e.g. 3,1,2-4), preview results live scrolling, and merge."),
            ("Watermarks", "Add text or image watermarks with angle, opacity, stagger, margins, behind/above toggle, and page range scope."),
            ("Print & N-Up Preview", "Configure copies, odd/even, N-up sheets per page, X/Y gaps, duplex flip guides, and exact printable margin cut previews."),
        ],
        example_title: "Example: Merging selected pages from two PDFs and a cover PNG",
        example_steps: &[
            "1. Click 'Combine PDF' in the Tools panel (or File -> Combine / Merge).",
            "2. Add a cover image and two PDFs, set page orders like '1-3,5', and verify in the scrollable preview pane.",
            "3. Click 'Merge & Open in Workspace' to open the combined PDF in a new tab.",
        ],
    },
    GuideSection {
        title: "8. Find & Replace, MCP & Shortcuts",
        summary: "Batch find and replace across pages or automate workflows via 49 MCP tools.",
        actions: &[
            ("Floating Find & Replace", "Press Ctrl+F to open Find & Replace (dockable to any side); search and replace Text, Font, Color, Images, or Vectors."),
            ("AI Agent MCP Server", "Run 'pede-ef.exe --mcp' for 49 token-compact JSON tools (see MCP Server Setup & Guide panel)."),
            ("Ribbon Command Search", "Press Ctrl+K or type in the top search bar next to View/Panels to jump directly to any tool, command, or panel."),
            ("Custom Shortcuts Panel", "Record key chords, bind built-in commands or Mod pipelines, and persist to shortcuts.json."),
        ],
        example_title: "Quick Keyboard Reference",
        example_steps: &[
            "V / H / T / B / R / I / K / S / M : Switch Tools   |   Ctrl+K : Ribbon Search",
            "Ctrl+F : Find & Replace   |   Ctrl+O / S / Shift+S / P : Open / Save / Save Copy / Print",
            "Ctrl+Z / Y / D / A : Undo / Redo / Duplicate / Select All   |   ] / [ / Ctrl+] / Ctrl+[ : Layers",
            "Alt+W/A/S/D/H/V : Align Object or Selected Measurement Endpoint   |   Shift+H/V : Flip | Del / Backspace : Delete",
        ],
    },
    GuideSection {
        title: "9. Tables, Formulas, Codes Studio, Mods & Panels",
        summary: "Extract ruled/merged-cell tables & math formulas, generate/scan 14 barcode formats, preview panels, and customize themes & mods.",
        actions: &[
            ("Spreadsheet / Table Extractor", "Detect vector outline grids + merged cells (colspan/rowspan) or layout tables across multi-page ranges; export .xlsx, CSV, TSV, Markdown, HTML, JSON."),
            ("Math Formula Extractor", "Reconstruct PDF fractions, superscripts, subscripts, and symbols into editable LaTeX; copy/export 7 formats or insert SVG."),
            ("Pop-Out QR & Barcode Studio", "Use Box Scan Region on the canvas, build Wi-Fi/vCard/Email/Geo templates, and generate 14 barcode formats (QR, Aztec, DataMatrix, PDF417, Code128, EAN, UPC, etc.)."),
            ("View / Panels & Themes / Mods", "Hover panels in View / Panels (even closed ones) to preview placement; click L/R/T/B/C/Win to move or set side. Drop folders or *.json mods into mods/ and adjust opacity/background images in Preferences."),
            ("SFNT Font Viewer & Cross-Page Select", "Inspect font styles and specimen waterfalls, right-click any glyph to copy/save/insert its SVG path, and marquee/lasso select across multiple visible pages."),
        ],
        example_title: "Example: Extracting a multi-page ruled table to Excel",
        example_steps: &[
            "1. Open Tables & Sheets from View / Panels or Tools -> Tables.",
            "2. Enable 'Stitch consecutive multi-page tables', set a page range, and click 'Detect Page Range' (or drag 'Box Extract Table').",
            "3. Inspect detected merges/cells in the spreadsheet grid and click 'Save .xlsx...'.",
        ],
    },
];

pub fn show_guide_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_guide_modal {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.show_guide_modal = false;
        return;
    }

    let accent = to_color32(&state.theme.active.colors.accent);
    let mut open = state.show_guide_modal;
    let mut open_about = false;

    egui::Window::new("User Guide & Examples")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([780.0, 560.0])
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter guide:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.guide_search_query)
                        .desired_width(280.0)
                        .hint_text("Search workflows, shortcuts, OCR, combine..."),
                );
                if !state.guide_search_query.is_empty() && ui.small_button("Clear").clicked() {
                    state.guide_search_query.clear();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small("Press Ctrl+K anytime to search all actions in the ribbon");
                });
            });
            ui.separator();

            let q = state.guide_search_query.trim().to_ascii_lowercase();
            ui.columns(2, |cols| {
                // Left topic selector (narrowed via horizontal ratio or clean buttons)
                cols[0].set_max_width(220.0);
                cols[0].strong("Topics");
                cols[0].add_space(4.0);
                for (idx, sec) in GUIDE_SECTIONS.iter().enumerate() {
                    let selected = state.guide_selected_tab == idx && q.is_empty();
                    if cols[0].selectable_label(selected, sec.title).clicked() {
                        state.guide_selected_tab = idx;
                        state.guide_search_query.clear();
                    }
                }
                cols[0].separator();
                if cols[0].small_button("Quick Jump: Combine PDFs").clicked() {
                    state.show_merge_modal = true;
                }
                if cols[0].small_button("Quick Jump: Settings").clicked() {
                    state.focus_panel(PanelId::Settings);
                }
                if cols[0].small_button("Quick Jump: MCP Guide").clicked() {
                    state.focus_panel(PanelId::Mcp);
                }

                // Right details pane
                let ui = &mut cols[1];
                egui::ScrollArea::vertical()
                    .id_salt("guide_content_scroll")
                    .max_height(410.0)
                    .show(ui, |ui| {
                        let sections: Vec<&GuideSection> = if q.is_empty() {
                            vec![&GUIDE_SECTIONS[state.guide_selected_tab.min(GUIDE_SECTIONS.len() - 1)]]
                        } else {
                            GUIDE_SECTIONS
                                .iter()
                                .filter(|s| {
                                    s.title.to_ascii_lowercase().contains(&q)
                                        || s.summary.to_ascii_lowercase().contains(&q)
                                        || s.example_title.to_ascii_lowercase().contains(&q)
                                        || s.actions.iter().any(|(a, d)| {
                                            a.to_ascii_lowercase().contains(&q)
                                                || d.to_ascii_lowercase().contains(&q)
                                        })
                                        || s.example_steps
                                            .iter()
                                            .any(|st| st.to_ascii_lowercase().contains(&q))
                                })
                                .collect()
                        };

                        if sections.is_empty() {
                            ui.weak("No matching guide sections found.");
                            return;
                        }

                        for sec in sections {
                            ui.heading(sec.title);
                            ui.label(sec.summary);
                            ui.add_space(6.0);
                            for &(name, desc) in sec.actions {
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(accent, egui::RichText::new(format!("• {name}:")).strong());
                                    ui.label(desc);
                                });
                            }
                            ui.add_space(8.0);
                            egui::Frame::NONE
                                .stroke(egui::Stroke::new(1.0, accent.linear_multiply(0.6)))
                                .corner_radius(4.0)
                                .inner_margin(8.0)
                                .show(ui, |ui| {
                                    ui.strong(sec.example_title);
                                    ui.add_space(3.0);
                                    for step in sec.example_steps {
                                        ui.label(*step);
                                    }
                                });
                            ui.add_space(10.0);
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .checkbox(&mut state.show_guide_on_startup, "Show User Guide on startup")
                    .on_hover_text("Toggle whether this guide opens automatically whenever pede-ef starts")
                    .changed()
                {
                    state.save_display_prefs();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        state.show_guide_modal = false;
                    }
                    if ui.button("About pede-ef").clicked() {
                        open_about = true;
                    }
                });
            });
        });

    if !open {
        state.show_guide_modal = false;
    }
    if open_about {
        state.show_about_modal = true;
    }
}

pub fn show_about_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_about_modal {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.show_about_modal = false;
        return;
    }

    let mut open = state.show_about_modal;
    let portable_dir = crate::theme::portable_root().display().to_string();

    egui::Window::new("About pede-ef")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(440.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                show_full_logo(ui, &state.theme.active, 210.0);
                ui.add_space(6.0);
                ui.heading("pede-ef - pdf editor");
                ui.small(format!("Version {} · PolyForm Noncommercial 1.0.0", env!("CARGO_PKG_VERSION")));
            });
            ui.separator();
            ui.label(
                "High-performance portable Rust PDF studio and MCP server built for multi-gigabyte, \
                 multi-thousand-page PDFs with direct visual manipulation, multi-mode OCR, \
                 font inspection/synthesis, calibrated measurements, and AI automation.",
            );
            ui.add_space(6.0);
            ui.small(format!("Portable root: {portable_dir}"));
            ui.small("No registry keys or %APPDATA% state written; themes and layout stay portable beside the binary.");
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Open User Guide").clicked() {
                    state.show_about_modal = false;
                    state.show_guide_modal = true;
                }
                if ui.button("MCP Server Setup").clicked() {
                    state.show_about_modal = false;
                    state.focus_panel(PanelId::Mcp);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        state.show_about_modal = false;
                    }
                });
            });
        });

    if !open {
        state.show_about_modal = false;
    }
}

#[cfg(test)]
mod tests {
    use super::{filter_search_commands, SEARCH_COMMANDS};

    #[test]
    fn ribbon_search_filters_tools_panels_ocr_and_help() {
        assert_eq!(filter_search_commands("").len(), SEARCH_COMMANDS.len());

        let ocr = filter_search_commands("ocr cropped");
        assert!(!ocr.is_empty());
        assert!(ocr.iter().any(|c| c.label.contains("Cropped Scan Glyphs")));

        let print = filter_search_commands("Ctrl+P");
        assert!(print.iter().any(|c| c.label.contains("Print")));

        let guide = filter_search_commands("guide");
        assert!(guide.iter().any(|c| c.label.contains("User Guide")));

        let about = filter_search_commands("about");
        assert!(about.iter().any(|c| c.label.contains("About")));

        assert!(filter_search_commands("table").iter().any(|c| c.label.contains("Table")));
        assert!(filter_search_commands("formula").iter().any(|c| c.label.contains("Formula")));
        assert!(filter_search_commands("qr").iter().any(|c| c.label.contains("QR")));
        assert!(filter_search_commands("shortcut").iter().any(|c| c.label.contains("Shortcuts")));
        assert!(filter_search_commands("fullscreen").iter().any(|c| c.label.contains("Fullscreen")));
        assert!(filter_search_commands("F5").iter().any(|c| c.label.contains("Present from Slide 1")));
        assert!(filter_search_commands("Shift+F5").iter().any(|c| c.label.contains("Present from Current Slide")));
    }
}
