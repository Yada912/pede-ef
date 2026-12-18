# Architecture & Extension Recipes

## Crate Dependency Graph

```mermaid
flowchart TD
    app["pede-ef-app (CLI / GUI + --mcp entry)"] --> ui["pede-ef-ui (eframe/egui, dock, canvas, rulers)"]
    app --> mcp["pede-ef-mcp (rmcp stdio server, 49 tools)"]
    ui --> render["pede-ef-render (Hybrid PDFium + wireframe, 3-mode OCR, glyph_font, glyph_atlas)"]
    ui --> core["pede-ef-core (memmap2, lopdf ops, tables, formulas, SVG, rxing codes, ttf-parser)"]
    ui --> plugin["pede-ef-plugin-api (ThemeSpec + opacity/bg, drop-in Mods, PanelId, CommandRegistry)"]
    mcp --> render
    mcp --> core
    render --> core
```

## Knowledge Graph Maintenance (`graphify-out/`)

- The persistent workspace knowledge graph lives in `graphify-out/` (`graph.json`, `GRAPH_REPORT.md`, `graph.html`, and community wiki pages under `graphify-out/wiki/index.md`).
- Agents should check `graphify-out/wiki/index.md` or run `graphify query "<question>"` / `graphify path` / `graphify explain` before broad file reads, and run `graphify update .` after code changes (AST-only, zero LLM cost).

## Dual-Engine Dataflow

1. **Structural & Large-File Engine (`pede-ef-core`)**:
   - Opens multi-GB files via `memmap2::Mmap` without loading the entire object graph eagerly.
   - Structural mutations (`pages`, `merge`, `metadata`, `svg`, `images`, `links`, `watermark`, `sign`) operate directly on `lopdf::Document` and support `ExportMode::OriginalContextIncremental` (appends incremental delta revisions cleanly).
   - Non-destructive work saves into `.pedeef` project directories with a JSON-lines WAL journal (`safe_project.rs`).
2. **Visual & Direct-Manipulation Engine (`pede-ef-render`)**:
   - Dynamically binds `vendor/pdfium/pdfium.dll` (via `PDFium`) at runtime; falls back gracefully to a structural wireframe renderer if absent.
   - Offloads page/thumbnail rasterization to `RenderWorker` backed by a byte-budgeted `RenderCache` (configurable MB budget in Settings); multi-page layouts queue full-zoom `RenderJob`s for all visible pages alongside thumbnails.
   - Visual transforms (`translate`, `scale`, `rotate`, `align`, `set_bounds`, `delete`), original-font inline editing, font replacement (`change_text_objects_font`), Z-order layer permutation, and raw/transparent/white-bg image extraction operate in-memory and sync back to `AppState::cached_pdf_bytes` via `apply_pdfium_mutation` (or `commit_bytes_to_session` in MCP).
   - Multi-page marquee/lasso selection (`multi_page_selection`) spans across all visible pages and applies edits/deletions (`Delete` / `Backspace`) atomically per page.
   - Rendering consistency across visual mutations preserves object clip paths (`transform_clip_paths_raw` via `FPDFPageObj_TransformClipPath`) during transforms and snapshots/restores explicit `SavedObjPaint` colors/stroke attributes across layer reordering and font switching.
   - Multi-mode OCR (`ocr.rs`, `glyph_font.rs`, `glyph_atlas.rs`) enhances crops before WinRT OCR, synthesizes `.ttf` glyphs with closest-font fallback, builds baseline-aligned transparent glyph atlases with 4-edge bilinear background cloning, and powers Box OCR drag-box word selection, while `panels/guide_about.rs` drives `Ctrl+K` ribbon command search, the startup User Guide modal, and the About dialog.
3. **Structured Extraction, Codes, UI Chrome & Extensibility**:
   - **Tables (`ops/tables.rs`, `panels/tables.rs`)**: Extracts tables first by parsing vector cell rule outlines + thin filled dividers (`RuledOutline`) with `rowspan`/`colspan` merged-cell reconstruction and booktabs horizontal-rule slicing, then falls back cleanly to whitespace-valley / alignment / wrapping heuristics (`LayoutHeuristic`), supporting consecutive multi-page stitching and export to `.xlsx`, CSV, TSV, Markdown, HTML, and JSON.
   - **Formulas (`ops/formulas.rs`, `panels/formulas.rs`)**: Reconstructs fractions, superscripts, subscripts, and Greek/math notation into editable LaTeX with live preview, 7 output formats (`LaTeX`, `MathML`, `Unicode`, `AsciiMath`, `Typst`, `PlainText`, `SVG`), and direct SVG placement onto PDF pages.
   - **QR & Barcodes (`ops/codes.rs`, `panels/codes.rs`)**: Dedicated pop-out studio supporting `ActiveTool::BoxCodeScan`, structured templates, 14 `rxing` encoder formats, transparency/color options, PNG/SVG export, and direct page insertion.
   - **Unified Panel Chrome, Shortcuts & Drop-in Mods**: Shared `panel_section_card` / `panel_toolbar_bar` / `panel_empty_state` helpers (`widgets.rs`), per-panel `PanelOpenTarget` placement with live screen-rect preview (`layout.rs`, `app.rs`), live key-chord recorder (`shortcuts.rs`, `panels/shortcuts.rs`), full theme opacity/image backgrounds (`theme.rs`, `panels/console_settings.rs`), and auto-discovered folder or single-file `.json` mods (`mods/`).

## Coordinate & Calibration Math

- **PDF Space**: Bottom-left origin in points (`1 pt = 1/72 in = 25.4/72 mm`).
- **Logical Screen Px**: `px_per_pt = zoom * 96.0 / 72.0`.
- **1:1 Real-Life Physical Scale**:
  Given monitor physical pixel density `monitor_physical_ppi` (auto-detected via Win32 `GetDeviceCaps(HORZSIZE / DESKTOPHORZRES)` or calibrated in Settings -> Rulers using a physical 50 mm bar) and OS UI scale `pixels_per_point`:
  `zoom_real = monitor_physical_ppi / (96.0 * pixels_per_point)`
  At `zoom = zoom_real`, 1 cm on screen measures 1.0 cm in physical space.

## How to Extend `pede-ef` (Minimal Diff Checklist)

### 1. Add a Core PDF Operation
1. Implement a pure function in `crates/pede-ef-core/src/ops/<module>.rs` taking `&mut lopdf::Document` and returning `Result<...>`.
2. Add a unit/integration test in `crates/pede-ef-core/tests/engine_tests.rs` and verify with `cargo test -p pede-ef-core`.

### 2. Add a Dockable UI Panel
1. Add the enum variant to `PanelId` (`title()` + `all_dockable()`) in `crates/pede-ef-plugin-api/src/commands.rs`.
2. Add panel renderer `crates/pede-ef-ui/src/panels/<name>.rs` and wire it in `panels/mod.rs`, `layout.rs`, and `toolbar.rs`.
3. Use `IconKind` in `icons.rs` for any buttons (zero Unicode emojis/symbols).

### 3. Add an MCP Tool
1. Define a `#[derive(Debug, Deserialize, JsonSchema)]` request struct in `crates/pede-ef-mcp/src/lib.rs`.
2. Implement `#[tool(...)] pub async fn pdf_<name>` using `with_doc_mut`, `with_doc_and_save`, or `export_bytes_for_target` + `commit_bytes_to_session`, returning compact JSON via `ok_json(...)`.
3. Add its entry to `pdf_guide` catalog, `MCP_TOOLS` in `crates/pede-ef-ui/src/panels/mcp_guide.rs`, `docs/MCP_AGENT_GUIDE.md`, and `crates/pede-ef-mcp/tests/mcp_tests.rs`.
