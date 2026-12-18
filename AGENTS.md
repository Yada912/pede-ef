# AGENTS.md — Developer & AI Agent Context Guide

High-signal project map, architecture invariants, and fast verification commands for **pede-ef** (`pede-ef - pdf editor` v0.4.0). Read this before scanning the codebase to save tokens and avoid rediscovering known constraints. Additional tool-specific entrypoints pointing here live in `CLAUDE.md`, `.github/copilot-instructions.md`, and `.cursor/rules/pede-ef.mdc`.

## Knowledge Graph First (Lowest Token Cost)

This repository maintains a persistent `graphify` knowledge graph under `graphify-out/` (`graph.json`, `GRAPH_REPORT.md`, `graph.html`, `wiki/index.md`):

- **Before scanning source files**, query the graph instead of grepping raw code:
  - `graphify query "<question>"` — BFS architecture/feature context (pass `--budget 1500` or `--dfs`)
  - `graphify path "<NodeA>" "<NodeB>"` — shortest connection path between two components
  - `graphify explain "<SymbolOrFile>"` — focused neighborhood & summary
  - `graphify affected "<SymbolOrFile>"` — reverse dependency impact check before editing
  - `graphify god-nodes --top 10` — inspect core architectural hubs
- Navigate `graphify-out/wiki/index.md` for community-organized docs, or open `graphify-out/graph.html` visually in a browser.
- **After modifying code files**, keep the graph fresh (AST-only, zero LLM token cost):
  ```powershell
  graphify update .
  ```

## What `pede-ef` Is

**pede-ef** is a portable, high-performance Rust desktop PDF studio + MCP server built for gigabyte-scale PDFs (hundreds to thousands of pages), Adobe/Figma-grade direct canvas editing, and AI-agent automation.

### Current Capabilities
- **Memory-Mapped Engine (`pede-ef-core`)**: Zero-copy `memmap2` loading, lazy page tree indexing, `.pedeef` non-destructive SafeProject bundles with WAL recovery, incremental (`OriginalContextIncremental`) and repacked export, `%%EOF` revision browser, metadata + OS file timestamp/attribute editing.
- **Document & Page Manipulation**: Drag-and-drop PDF/image merging with custom page ranges and live scrollable result preview, page reorder/delete/extract/rotate/orientation/custom paper resize, custom watermarks, page export to 7 image formats (`png`, `jpg`, `webp`, `bmp`, `tiff`, `ico`, `tga`).
- **Canvas, Vector, Image, Text & Measurement**: Multi-tab documents, 4-edge calibrated rulers (`mm`/`cm`/`in`/`pt`/`px`), point-to-point distance measurement tool (`M`), 1:1 real-life physical monitor calibration (`GetDeviceCaps` EDID PPI + manual ruler bar), simultaneous multi-view splits (Side-by-Side / Top-Bottom / Quad) & multi-page layouts (Vertical / Horizontal / Grid) with full-zoom sibling rendering, cross-page marquee/lasso multi-selection (`multi_page_selection`), Figma-style corner resize/rotate/align shortcuts (`Delete` & `Backspace`), 11 vector shape primitives, pure-Rust SVG vector importer, Form XObject recursive raw/transparent/white-bg image extraction, original-font text editing + font switching + system font search + SFNT Font Viewer (`specimen`, variants, glyph SVG copy/save/insert via `ttf-parser`), OCR arrangement + scan-appearance mimicry + TrueType (`.ttf`) glyph synthesizer (`glyph_font.rs`) + cropped glyph atlas, dedicated pop-out QR & Barcode Studio (scanning + 14-format `rxing` generator + Box Code Scan), outline-aware & merged-cell Spreadsheet/Table extractor (`.xlsx`/`CSV`/`TSV`/`MD`/`HTML`/`JSON` + multi-page stitch), Math Formula extractor (`LaTeX`/`MathML`/`Unicode`/`AsciiMath`/`Typst`/`SVG`), selection-attached hyperlinks, handwritten/typed signatures, customizable keyboard shortcuts (`shortcuts.rs`), and multi-page Find & Replace.
- **AI Agent Integration (`pede-ef-mcp`)**: `stdio` MCP server (`pede-ef.exe --mcp`) exposing **49 compact-JSON tools** covering full document inspection, batch mutation (`pdf_batch`), search/replace, OCR, QR scanning, measurement, and shapes/SVG.

### Extension Points
- JSON Themes (`themes/*.json`, hot-reloaded) with full `ThemeColors`, `ThemeMetrics`, `ThemeOpacity` alpha sliders, and `ThemeBackgrounds` image overlays (`Cover`/`Contain`/`Tile`/`Stretch`).
- Drop-in Mods (`mods/<id>/mod.json` or single-file `mods/*.json` via `pede-ef-plugin-api`) contributing themes, panel background images, shortcut hooks (`ModShortcutHook`), and multi-step pipelines (`ModActionPipeline`), with live `Rescan Mods` & enable/disable toggles in Preferences.
- Dockable/pop-out panels via `PanelId` in [commands.rs](crates/pede-ef-plugin-api/src/commands.rs) and `show_*` renderers in `crates/pede-ef-ui/src/panels/`, with per-panel `PanelOpenTarget` placement and `View / Panels` live screen-rect hover preview.

## Workspace Folder & File Map

```
pede-ef/
├── Cargo.toml                         Workspace deps (egui 0.38 / lopdf 0.48 / pdfium-render 0.9 / rmcp 3.12 / rxing 0.9 / ttf-parser 0.25)
├── crates/
│   ├── pede-ef-app/src/main.rs        CLI (`--version`, `--mcp`) + eframe GUI launcher
│   ├── pede-ef-plugin-api/src/        ThemeSpec (`ThemeOpacity`, `ThemeBackgrounds`), ModManifest, PanelId, CommandRegistry
│   ├── pede-ef-core/src/
│   │   ├── mmap_doc.rs / safe_project.rs / history.rs
│   │   └── ops/
│   │       ├── pages.rs / merge.rs / export.rs / metadata.rs / fs_props.rs
│   │       ├── images.rs              Raw/transparent/white-bg image extraction & placement
│   │       ├── svg.rs                 Pure-Rust SVG -> PDF path converter
│   │       ├── codes.rs               QR + 1D/2D barcode decoder & 14-format encoder (`rxing`)
│   │       ├── tables.rs              Outline/merged-cell & layout table detector + multi-page stitch + `.xlsx`/CSV/HTML/JSON
│   │       ├── formulas.rs            Math formula reconstructor (LaTeX/MathML/Typst/AsciiMath/Unicode/SVG)
│   │       ├── fonts.rs               Embedded font inspection, language coverage, SFNT metrics & glyph SVG extractor
│   │       └── text.rs / links.rs / sign.rs / vectors.rs / watermark.rs
│   ├── pede-ef-render/src/
│   │   ├── lib.rs                     HybridRenderer (PDFium dynamic load + wireframe fallback), 11 shapes, font switch
│   │   ├── ocr.rs                     3-mode OS OCR (approx font, vector/scan `.ttf`, cropped glyph atlas) + Box OCR preview
│   │   ├── glyph_font.rs              PDF vector path & raster bitmap -> SFNT `.ttf` synthesizer
│   │   ├── glyph_atlas.rs             Cropped transparent glyph sprites, background patch cloning & text composer
│   │   ├── worker.rs / cache.rs       Background tile/page renderer & LRU budget cache
│   ├── pede-ef-mcp/src/lib.rs         49 MCP tools (compact JSON, `pdf_guide`, `pdf_batch`, `pdf_find`, `pdf_replace`)
│   └── pede-ef-ui/src/
│       ├── app.rs                     Global shortcuts, View/Panels placement & hover preview, modals
│       ├── state.rs                   AppState, multi-page selection, Box region tools, mods, DisplayPrefs, Win32 PPI detect
│       ├── shortcuts.rs               ShortcutRegistry, live key-chord recorder, custom/mod shortcuts (`shortcuts.json`)
│       ├── canvas.rs                  Multi-view splits, full-zoom sibling pages, cross-page select, 4-edge rulers, Measure/OCR boxes
│       ├── icons.rs                   Custom painted `IconKind` vector icons + hover/danger icon buttons
│       ├── layout.rs                  DockState + pop-out viewports + PanelOpenTarget & screen rect prediction
│       ├── theme.rs / branding.rs / print.rs / watermark.rs / widgets.rs (unified panel chrome & font picker)
│       └── panels/                    toolbar, pages, tables, formulas, codes, shortcuts, measurements, inspector_objects,
│                                      find_replace, clipboard_history, layers, fonts_links_sign_meta (Font Viewer),
│                                      console_settings (Preferences/Mods), mcp_guide, guide_about (Ctrl+K, Guide, About)
├── docs/
│   ├── ARCHITECTURE.md                Crate graph, dataflow, coordinates, and extension recipes
│   └── MCP_AGENT_GUIDE.md             Token-optimized MCP workflow & tool catalog
├── graphify-out/                      Persistent knowledge graph (`graph.json`, `GRAPH_REPORT.md`, `graph.html`, `wiki/`)
├── mods/                              Drop-in mods (`midnight-glass/`, `quick-workflows/`, single-file `*.json`)
├── themes/                            `dark.json`, `light.json`
├── scripts/                           `fetch-pdfium.ps1`, `package-release.ps1`
└── vendor/pdfium/pdfium.dll           Runtime PDFium binary (copied next to built exe by `build.rs`)
```

## Windows Build & Test Pipeline (Fast Token-Efficient Loop)

All commands run in PowerShell with the GNU toolchain on `PATH`:

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin;C:\msys64\ucrt64\bin;C:\Windows\System32;C:\Windows"

# Fast per-crate checks while iterating (avoid rebuilding the entire workspace)
cargo test -p pede-ef-core
cargo test -p pede-ef-render
cargo test -p pede-ef-mcp
cargo test -p pede-ef-ui --lib

# Full pre-PR verification (must pass with 0 warnings)
cargo test --workspace

# Release binary build (safely move a locked running exe first if needed)
cargo build --release -p pede-ef-app
.\target\release\pede-ef.exe --version
```

## Critical Invariants & Known Pitfalls

1. **Universal Copy/Cut/Paste**: `egui-winit` consumes `Ctrl+C`/`X`/`V` into `egui::Event::Copy`/`Cut`/`Paste`/`PasteImage` before `Key::C`/`V` fires. Handle those events in `app.rs` when `!ctx.egui_wants_keyboard_input()`.
2. **PDFium Object Detach Quirk**: `FPDFTextObj_GetText` (`t_obj.text()`) requires the object to remain attached to its `PdfPage`. Always capture text strings, bounds, and colors before calling `remove_object_at_index(0)`.
3. **Strict Portability**: Resolve runtime config/themes/mods relative to `portable_root()` (`themes/`, `mods/`, `workspace_layout.json`, `display_prefs.json`). Never write to `%APPDATA%` or the Windows Registry.
4. **Custom Icons Only**: Do not add Unicode symbol glyphs or emojis to UI buttons; add a painted `IconKind` variant in `crates/pede-ef-ui/src/icons.rs`.
5. **egui 0.38 Method Names**: Use `ColorImage::resolution()` and `TextureHandle::resolution_vec2()` (`.size()` / `.size_vec2()` are deprecated).
6. **PDF Coordinates**: `x_pt, y_pt` are bottom-left of `MediaBox` (`72 pt = 1 inch = 25.4 mm = 96 logical px`). Top-left UI rulers measure Y downward from page top for visual consistency.
7. **Clip-Path & Paint Preservation (`pede-ef-render`)**: `transform_page_objects` updates clip paths via `PDFIUM_RAW` (`FPDFPageObj_TransformClipPath`) alongside affine transforms; `reorder_page_objects` and `change_text_objects_font` snapshot/restore `SavedObjPaint` so moving or reordering objects never crops or drifts colors.
8. **Dual-Toolchain CI (`--locked`)**: GitHub CI/Release builds on `windows-latest` (MSVC) with `--locked`; avoid GNU-only FFI types and always refresh `Cargo.lock` after version or dependency changes.
