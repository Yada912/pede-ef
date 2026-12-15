# AGENTS.md — Developer & AI Agent Context Guide

High-signal project map, architecture invariants, and fast verification commands for **pede-ef** (`pede-ef - pdf editor` v0.3.0). Read this before scanning the codebase to save tokens and avoid rediscovering known constraints. Additional tool-specific entrypoints pointing here live in `CLAUDE.md`, `.github/copilot-instructions.md`, and `.cursor/rules/pede-ef.mdc`.

## What `pede-ef` Is

**pede-ef** is a portable, high-performance Rust desktop PDF studio + MCP server built for gigabyte-scale PDFs (hundreds to thousands of pages), Adobe/Figma-grade direct canvas editing, and AI-agent automation.

### Current Capabilities
- **Memory-Mapped Engine (`pede-ef-core`)**: Zero-copy `memmap2` loading, lazy page tree indexing, `.pedeef` non-destructive SafeProject bundles with WAL recovery, incremental (`OriginalContextIncremental`) and repacked export, `%%EOF` revision browser, metadata + OS file timestamp/attribute editing.
- **Document & Page Manipulation**: Drag-and-drop PDF/image merging with custom page ranges and live scrollable result preview, page reorder/delete/extract/rotate/orientation/custom paper resize, custom watermarks, page export to 7 image formats (`png`, `jpg`, `webp`, `bmp`, `tiff`, `ico`, `tga`).
- **Canvas, Vector, Image, Text & Measurement**: Multi-tab documents, 4-edge calibrated rulers (`mm`/`cm`/`in`/`pt`/`px`), point-to-point distance measurement tool (`M`), 1:1 real-life physical monitor calibration (`GetDeviceCaps` EDID PPI + manual ruler bar), simultaneous multi-view splits (Side-by-Side / Top-Bottom / Quad) & multi-page layouts (Vertical / Horizontal / Grid), Figma-style selection/marquee/lasso/corner resize/rotate/align shortcuts, 11 vector shape primitives, pure-Rust SVG vector importer, Form XObject recursive raw/transparent/white-bg image extraction, original-font text editing + font switching + system font search, OCR arrangement + scan-appearance mimicry + TrueType (`.ttf`) glyph synthesizer (`glyph_font.rs`), QR & 1D/2D barcode scanning (`rxing`), selection-attached hyperlinks, handwritten/typed signatures, and multi-page Find & Replace.
- **AI Agent Integration (`pede-ef-mcp`)**: `stdio` MCP server (`pede-ef.exe --mcp`) exposing **49 compact-JSON tools** covering full document inspection, batch mutation (`pdf_batch`), search/replace, OCR, QR scanning, measurement, and shapes/SVG.

### Extension Points
- JSON Themes (`themes/*.json`, hot-reloaded) & Mods (`mods/<id>/mod.json` via `pede-ef-plugin-api`).
- Dockable/pop-out panels via `PanelId` in [commands.rs](crates/pede-ef-plugin-api/src/commands.rs) and `show_*` renderers in `crates/pede-ef-ui/src/panels/`.

## Workspace Folder & File Map

```
pede-ef/
├── Cargo.toml                         Workspace deps (egui 0.38 / lopdf 0.48 / pdfium-render 0.9 / rmcp 3.12 / rxing 0.9)
├── crates/
│   ├── pede-ef-app/src/main.rs        CLI (`--version`, `--mcp`) + eframe GUI launcher
│   ├── pede-ef-plugin-api/src/        ThemeSpec JSON, ModManifest, PanelId, CommandRegistry
│   ├── pede-ef-core/src/
│   │   ├── mmap_doc.rs / safe_project.rs / history.rs
│   │   └── ops/
│   │       ├── pages.rs / merge.rs / export.rs / metadata.rs / fs_props.rs
│   │       ├── images.rs              Raw/transparent/white-bg image extraction & placement
│   │       ├── svg.rs                 Pure-Rust SVG -> PDF path converter
│   │       ├── codes.rs               QR + 1D/2D barcode decoder (`rxing`)
│   │       ├── fonts.rs / text.rs / links.rs / sign.rs / vectors.rs / watermark.rs
│   ├── pede-ef-render/src/
│   │   ├── lib.rs                     HybridRenderer (PDFium dynamic load + wireframe fallback), 11 shapes, font switch
│   │   ├── ocr.rs                     3-mode OS OCR (approx font, vector/scan `.ttf`, cropped glyph atlas) + Box OCR preview
│   │   ├── glyph_font.rs              PDF vector path & raster bitmap -> SFNT `.ttf` synthesizer
│   │   ├── glyph_atlas.rs             Cropped transparent glyph sprites, background patch cloning & text composer
│   │   ├── worker.rs / cache.rs       Background tile/page renderer & LRU budget cache
│   ├── pede-ef-mcp/src/lib.rs         49 MCP tools (compact JSON, `pdf_guide`, `pdf_batch`, `pdf_find`, `pdf_replace`)
│   └── pede-ef-ui/src/
│       ├── app.rs                     Global shortcuts (`Event::Copy/Cut/Paste`, `Ctrl+F`), queued layout actions, modals
│       ├── state.rs                   AppState, tabs, clipboard, DisplayPrefs, RulerUnit, Win32 PPI detect
│       ├── canvas.rs                  Resizable multi-view splits, grid/aspect layouts, 4-edge rulers, Measure & Box OCR overlay
│       ├── icons.rs                   Custom painted `IconKind` vector icons (use instead of Unicode symbols)
│       ├── layout.rs / theme.rs / branding.rs / print.rs / watermark.rs / widgets.rs (grouped font picker)
│       └── panels/                    toolbar, pages, measurements, inspector_objects, find_replace, clipboard_history,
│                                      layers, fonts_links_sign_meta (Font Viewer), console_settings, mcp_guide,
│                                      guide_about (ribbon search Ctrl+K, startup User Guide modal, About)
├── docs/
│   ├── ARCHITECTURE.md                Crate graph, dataflow, coordinates, and extension recipes
│   └── MCP_AGENT_GUIDE.md             Token-optimized MCP workflow & tool catalog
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
