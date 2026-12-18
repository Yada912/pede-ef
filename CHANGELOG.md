# Changelog

All notable changes to **pede-ef** are documented here.

## [v0.4.0] - 2026-12-18

### Highlights
- **Outline-Aware & Merged-Cell Spreadsheet / Table Extractor (`PanelId::Tables`)**:
  - Detects tables directly from PDF vector cell outlines and thin filled dividers (`TableDetectionMode::RuledOutline`), reconstructing rectangular `rowspan`/`colspan` merged cells as well as booktabs horizontal-rule tables (`tables.rs`).
  - Falls back cleanly on borderless tables (`TableDetectionMode::LayoutHeuristic`) using word-space grouping, whitespace-valley column gutters, left/right/center alignment, wrapped-line folding, and spanning header colspan inference.
  - Supports **Box Extract Table**, Active Page, Multi-Page Range stitching (skipping continuation headers + remapping merges), separate editable spreadsheet tabs, and export/copy to OOXML `.xlsx` (with `<mergeCells>`), CSV, TSV, Markdown, HTML (`rowspan`/`colspan`), and JSON.
- **Math Formula Extractor & Editor (`PanelId::Formulas`)**:
  - Reconstructs fractions, superscripts, subscripts, integrals, radicals, and Greek/math symbols into editable LaTeX with live rendered preview, quick-insert symbol palettes, 7 export formats (`LaTeX`, `MathML`, `Unicode`, `AsciiMath`, `Typst`, `PlainText`, `SVG`), and direct PDF page SVG insertion (`formulas.rs`).
- **Dedicated Pop-Out QR & Barcode Studio (`PanelId::Codes`)**:
  - Pops out into its own window by default (`PanelOpenTarget::PopOutWindow`); supports **Box Scan Region** (`Tools -> Scan & Find -> QR / Barcode`), high-DPI selection/page scanning, structured payload templates (`Plain/URL`, `Wi-Fi`, `vCard`, `Email`, `SMS`, `Geo`), error correction (`L/M/Q/H`), transparency/colors, PNG/SVG preview & export, **Add to Active Page**, and all **14 `rxing` encoder formats**.
- **Unified Panel Chrome, `View / Panels` Placement & Live Screen Previews**:
  - Standardized panel cards, toolbars, empty states, and hover/danger highlights on Close & Trash buttons (`widgets.rs`, `icons.rs`).
  - Overhauled **View / Panels** with 1-click placement buttons (`L`, `R`, `T`, `B`, `C`, `Win`) backed by `display_prefs.json` plus live hover overlays showing active panels, background tabs, floating windows, and predicted placement rectangles for closed panels (`app.rs`, `layout.rs`).
- **Multi-Page Rendering, Cross-Page Selection & Font Viewer Upgrades**:
  - Sibling pages in multi-page layouts now queue crisp full-zoom tiles alongside thumbnails; Box & Lasso Select span seamlessly across multiple visible pages (`multi_page_selection`), and `Backspace` deletes selected objects alongside `Delete`.
  - Expanded **Font Viewer** (`fonts.rs` `ttf-parser` + `fonts_links_sign_meta.rs`) with style/variant switching, SFNT metrics, multi-size specimen waterfalls, and right-click glyph context menu to copy/save/insert glyph SVG paths.
- **Full Theme Styling, Drop-In Mods & Keyboard Shortcuts Panel (`PanelId::Shortcuts`)**:
  - Added full theme opacity sliders (`ThemeOpacity`) and per-panel/canvas/global image backgrounds (`ThemeBackgrounds` with `Cover`/`Contain`/`Tile`/`Stretch` + scrim) configurable in **Preferences**.
  - Added folder (`mods/<id>/mod.json`) and single-file (`mods/*.json`) drop-in mod auto-discovery with bundled [`midnight-glass`](mods/midnight-glass/mod.json) and [`quick-workflows`](mods/quick-workflows/mod.json) mods, shortcut hooks (`ModShortcutHook`), multi-step pipelines (`ModActionPipeline`), and live `Rescan Mods` toggles.
  - Added searchable **Keyboard Shortcuts** panel (`shortcuts.rs`) with live key-chord capture, conflict detection, custom command/mod bindings, and `shortcuts.json` persistence.
- **Persistent Knowledge Graph (`graphify-out/`) & License Update**:
  - Added a persistent AST + documentation knowledge graph under `graphify-out/` (`graph.json`, `GRAPH_REPORT.md`, `graph.html`, `wiki/index.md`) to accelerate contributor & AI agent onboarding.
  - Relicensed under the **PolyForm Noncommercial License 1.0.0** ([LICENSE](LICENSE) / [NOTICE](NOTICE)) — open-source/public source, free for personal/educational/research/non-commercial use and open to community contributions, with commercial use prohibited without separate permission.

## [v0.3.0] - 2026-12-15

### Highlights
- **Ribbon Command Search (`Ctrl+K`), User Guide Startup Modal & About Dialog**:
  - Added a live command search bar directly beside **View / Panels** (`Ctrl+K`) covering tools, dockable panels, OCR modes, transforms/alignments, page layouts, file actions, and Help modals (`guide_about.rs`).
  - Added a categorized, searchable **User Guide & Examples** modal that opens automatically on first launch with a persistent **"Show User Guide on startup"** toggle (synced with **Settings -> Startup & Help**) plus an **About pede-ef** dialog under the new **Help** menu.
- **3-Mode OCR Overhaul & Box OCR Drag-Box Word Selection**:
  - Added pre-OCR `CatmullRom` upscaling, 2nd–92nd percentile contrast normalization, and unsharp masking (`run_ocr_enhanced`) before Windows OCR recognition.
  - **Mode 1 (Approximate Font + Scan Mimicry)**: Places reading-order text blocks matched to the nearest embedded/system font.
  - **Mode 2 (Synthesized Vector/Raster `.ttf`)**: Builds a TrueType glyph font (`glyph_font.rs`) from vector paths or upscaled/despeckled glyph crops with automatic per-block fallback to the closest font whenever a character is absent.
  - **Mode 3 (Cropped Scan Glyphs)**: Reworked `glyph_atlas.rs` with alpha-decontaminated character sprites, weighted valley segmentation, 4-edge bilinear background cloning, authentic clean initial line stamps, baseline-accurate glyph composition, and proportional PDF field resizing when editing scanned text fields.
  - **Box OCR Region Copy**: Capture any screen region of a page, then drag a marquee box directly over detected words (or single-click / double-click lines) and copy selected or all recognized text cleanly.
- **4-Edge Calibrated Rulers, 1:1 Physical Scale & Measurements Panel**:
  - Added continuous 4-edge rulers across all document views supporting `mm`, `cm`, `in`, `pt`, and `px`.
  - Added point-to-point distance **Measure** tool (`M`), Win32 `GetDeviceCaps` EDID PPI auto-detection + 50 mm physical calibration ruler bar, and one-click **1:1 Real Size Zoom**.
  - Added a dedicated **Measurements** dockable panel to inspect, copy values, jump to, delete, or align measurement endpoints against selected objects.
- **Simultaneous Multi-View Splits, Custom Grid Layouts & Drag-to-View**:
  - Split the canvas into resizable **Side-by-Side**, **Top-Bottom**, or **Quad** document views, switch page arrangements between **Vertical**, **Horizontal**, or right-click configurable **Grid** columns/tiling, and drag pages from the **Pages** panel onto any view.
  - Enforced aspect-preserving rendering for page thumbnails, canvases, and dropped images (no stretching).
- **Multi-Page Find & Replace (`Ctrl+F`), Font Viewer & Grouped Font Picker**:
  - Added floating-by-default dockable **Find & Replace** panel (`Ctrl+F`) to search and replace by text content, font/style, colors, vectors, or images across filtered page ranges.
  - Upgraded the **Fonts** panel into an interactive **Font Viewer** displaying document, synthesized/scanned, and system font families with page usage, style variants, and glyph previews, plus a grouped font selector in the Inspector.
- **11 Vector Shapes, Pure-Rust SVG Importer, 3-Mode Image Extraction & QR/Barcode Scanner**:
  - Added 11 parametric vector shape primitives with fill/outline styling, a pure-Rust SVG path importer (`svg.rs`), recursive Form XObject image extraction (`RawOriginal`, `ProcessedTransparent`, `ProcessedWhiteBg`), selection-attached hyperlinks, and right-click QR & 1D/2D barcode scanning (`rxing`).
- **Universal Copy/Cut/Paste, Drag & Drop, Panel Polish & Rendering Bug Fixes**:
  - Handled `egui::Event::Copy/Cut/Paste/PasteImage` globally with active-item highlighting in **Clipboard**, external file drag-and-drop overlays, a merge live preview, wrapping **Tools** buttons, and independent scrolling per panel.
  - Transformed object clip paths alongside affine moves/scales/rotations (`FPDFPageObj_TransformClipPath`) so moved objects never get cropped, and snapshotted/restored explicit `Text`/`Path` paint attributes (`SavedObjPaint`) across layer reordering and font switches so object colors never bleed across Z-order layers.
- **49 MCP Tools & AI-Assisted Contributor Guides**:
  - Expanded `pede-ef-mcp` from **37 -> 49** token-optimized tools (adding `pdf_guide`, `pdf_batch`, `pdf_find`, `pdf_replace`, `pdf_inspect_visual`, `pdf_add_shape`, `pdf_add_svg`, `pdf_transform_objects`, `pdf_extract_image_mode`, `pdf_change_text_font`, `pdf_scan_codes`, and `pdf_measure`).
  - Added `AGENTS.md`, `CLAUDE.md`, `.github/copilot-instructions.md`, `.cursor/rules/pede-ef.mdc`, `docs/ARCHITECTURE.md`, and `docs/MCP_AGENT_GUIDE.md`.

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
