# Changelog

All notable changes to **pede-ef** are documented here.

## [v0.2.0] - 2026-12-09

### Highlights
- **Native OCR Scan & Smart Text Arrangement**:
  - Added **OCR Scan Current Page** & **OCR Scan All Pages** directly inside the **Inspector / Selected PDF & Page Properties** view, **Tools & MCP** menu, Toolbar, Pages context menu, and **OCR Image Region** for selected images.
  - Uses Windows native `Windows.Media.Ocr.OcrEngine` with automatic multi-column gap splitting, reading-order sorting, background/ink RGB color sampling, and automatic font style matching (`Helvetica`, `Times`, `Courier` / Bold) + optional background cover for immediate editing.
- **Dark-Grey Canvas Selection & Auto-Return to Select**:
  - Box Select and Lasso Select can now begin cleanly on the dark-grey workspace margin outside the paper (`egui_dock` outer scrollbars/padding disabled on `Canvas`, exact `press_origin` / `latest_pos` tracking).
  - Tool actions (inline text edit, text box, shape, image placement/transform, hyperlink edit, signature stamp, and `Esc`) automatically return to the **Select** tool.
- **Figma-Style `Layers` Tab & Keyboard Shortcuts**:
  - New **Layers** dockable panel displaying reverse Z-order objects with type badges, editable inline `X` / `Y` numeric scrubbers, drag-and-drop layer reordering, and Front / Forward / Backward / Back buttons.
  - Added Figma shortcuts: `]` (Bring to Front), `[` (Send to Back), `Ctrl+]` (Bring Forward), `Ctrl+[` (Send Backward), `Ctrl+A` (Select All non-background objects), `Enter` (Inline edit selected text), `Shift+1` (Zoom to Fit), and `Shift+0` (Zoom 100%).
- **Customizable Text & Image Watermarks**:
  - New **Add Customizable Watermark** dialog (`Tools & MCP` menu & Toolbar) with live interactive page preview, supporting text (custom font, size, color) and image watermarks, adjustable scale, rotation angle, `/ExtGState` opacity, single-anchor positioning or tiled grid (H/V gaps, margin, staggered rows), and behind-content vs. foreground placement.
- **Expanded Metadata, OS Properties, Signatures, Previous Versions & Constant Footer Size**:
  - Expanded **Metadata** panel to edit PDF `CreationDate`/`ModDate`, OS NTFS **Date Created / Modified / Accessed** (`SetFileTime`), **Filename** (live in-place rename), **Owner** (NTFS owner display + editable `/Owner` & XMP `xmpRights:Owner`), OS **Attributes** (`Read-Only`, `Hidden`, `Archive`), PDF **Catalog Attributes** (`PDF Version`, `/Lang`, `PageLayout`, `PageMode`, `Trapped`), **Embedded Digital Signatures** (`/FT /Sig` metadata & removal), and **Catalog Signature Policy** (`/Perms /DocMDP` & `SigFlags`).
  - Added **Previous Versions & Snapshots** detector/extractor for incremental `%%EOF` revisions (Open Historical Revision in New Tab or Export to PDF) and `.pedeef` WAL status.
  - Added a constant **Current Disk Size -> Potential Size After Edits (±Delta)** indicator in both the **Footer Status Bar** and **Properties / Metadata** panels.
- **Custom Paper Size UI & Page-to-Image Extraction**:
  - Selecting `Custom` paper size now reveals inline Width/Height numeric controls with unit switching (`mm`, `pt`, `cm`, `in`), `↔ Swap`, `From Page`, and `ResizeMode` (`Fit`, `FillCrop`, `Stretch`, `CenterKeepScale`).
  - Right-clicking any page (or multi-page selection) offers **Extract Page(s) as Image...** at `150` / `300` / `600` DPI in **PNG, JPEG, WebP, BMP, TIFF, ICO, or TGA**.
- **Built-in `MCP Guide` Panel & 37 MCP Tools**:
  - Added a dedicated **MCP Guide** UI tab with 1-click JSON config copy (Claude Desktop / Cursor / Windsurf / Antigravity), live `--mcp` stdio `initialize` + `tools/list` self-test button, and searchable documentation for all **37 MCP tools** (adding `pdf_ocr_page`, `pdf_add_watermark`, `pdf_reorder_layers`, and `pdf_export_page_image`).

## [v0.1.0] - 2026-12-07

### Highlights
- **Portable Windows Release Packaging**: Multi-edition portable ZIP bundles (`Portable Full`, `Standalone Lite`, `MCP Agent Pack`) + `SHA256SUMS.txt`, automatic sibling asset discovery (`portable_root()`), zero installer, zero Registry writes.
- **Gigabyte-Scale Core (`pede-ef-core`)**: Zero-copy `memmap2` opening, lazy page/structure indexing, `.pedeef` safe project workspaces with WAL recovery, atomic saves, Undo/Redo, and `OriginalContextIncremental` vs. `CleanRepack` export.
- **Comprehensive Editor & IDE Workspace (`pede-ef-ui`)**:
  - Multi-tab document bar with live edits synced into **Combine PDFs & Images** and drag-to-reorder tabs.
  - Box select, Lasso select, Select Similar (`SameImage`, `SameTextContent`, `SameTextFormatting`, `SameColor`), `Shift` multi-select, instant `Esc` & empty-click deselect, and background-fill filtering.
  - Figma-style 8-point resize + outer-corner rotate handles, scrubber math fields, alignment shortcuts (`Alt+W/A/S/D/H/V`), flip (`Shift+H/V`), vector fill/stroke styling, and inline text editing preserving embedded fonts.
  - Drag-and-drop **Pages** organizer, **Clipboard** & **History** panels, 4-side dockable panels with pop-out native OS windows, customizable JSON themes (`dark.json`, `light.json`), system/custom UI fonts, and `Ctrl+Wheel` zoom.
  - Lossless image extraction/placement/images-to-pages, vector-to-SVG copy/export, embedded link CRUD, freehand/typed signatures, Info + XMP metadata editor, and Font Searcher Handoff Pack generation (`.ttf`/`.otf` + specimen sheets + HTML/JSON).
  - N-Up printing (`1/2/4/6/9/16-Up` or custom `cols × rows`, H/V gaps), Auto & Manual 2-Sided printing (custom back rotation, back column mirroring, X/Y offset calibration, clear step-by-step Print Guide, red fixed-margin cut preview).
  - Choice between **Save Changes to Current File (In-Place)** and **Save as Duplicate Copy & Switch Active File**.
- **Built-in MCP Server (`pede-ef-mcp`)**: 32 stdio JSON-RPC tools (`--mcp`) for AI coding agents and automation pipelines.
