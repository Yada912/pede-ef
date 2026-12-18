<p align="center">
  <img src="PeDe-eF%20logo.svg" alt="pede-ef logo" width="220" />
</p>

<h1 align="center">pede-ef — Portable Rust PDF Editor & MCP Server</h1>

<p align="center">
  High-performance, zero-install PDF editor, visual manipulator, 3-mode OCR & watermark workstation, outline-aware table & formula extractor, 14-format QR/barcode studio, N-Up/duplex print suite, and 49-tool Model Context Protocol (MCP) server engineered in Rust for gigabyte-scale, multi-thousand-page PDFs.
</p>

<p align="center">
  <a href="https://github.com/Yada912/pede-ef/releases/latest"><img src="https://img.shields.io/github/v/release/Yada912/pede-ef?include_prereleases&style=flat-square" alt="Latest Release" /></a>
  <a href="https://github.com/Yada912/pede-ef/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Yada912/pede-ef/ci.yml?branch=main&style=flat-square&label=CI" alt="CI Status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-orange?style=flat-square" alt="PolyForm Noncommercial License 1.0.0" /></a>
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange?style=flat-square" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/platform-Windows%20x64%20(Portable)-0078D6?style=flat-square" alt="Windows Portable" />
</p>

---

## Table of Contents

1. [What Is pede-ef?](#what-is-pede-ef)
2. [What's New in v0.4.0 (Changelog)](#whats-new-in-v040-changelog)
3. [Download & Release Editions](#download--release-editions)
4. [True Portability (Zero-Install, USB-Ready)](#true-portability-zero-install-usb-ready)
5. [Key Capabilities](#key-capabilities)
6. [How It Works (Architecture)](#how-it-works-architecture)
7. [How to Use It](#how-to-use-it)
8. [MCP Server Integration (AI Agents)](#mcp-server-integration-ai-agents)
9. [Building from Source & Creating Releases](#building-from-source--creating-releases)
10. [Customization: Themes, Mods & Shortcuts](#customization-themes-mods--shortcuts)
11. [Knowledge Graph & AI Contributor Guide](#knowledge-graph--ai-contributor-guide)
12. [Contributing & License](#contributing--license)

---

## What Is pede-ef?

**pede-ef** (`pede-ef - pdf editor`) is an open-source, self-contained Rust desktop PDF suite and headless automation engine built for people who want **Figma-style precision**, **IDE dockability**, **raw structural PDF control**, and **AI-agent interoperability** without bloat, installers, or cloud subscriptions.

Unlike browser-based or Electron PDF tools that load entire documents into RAM twice over, `pede-ef` maps files directly from disk via zero-copy `memmap2`, indexes pages lazily, caches rasterized tiles inside a strict byte-budgeted LRU worker, and defers structural `lopdf` reparses until exports or deep inspection require them.

---

## What's New in v0.4.0 (Changelog)

> Full release history lives in [CHANGELOG.md](CHANGELOG.md) and on [GitHub Releases](https://github.com/Yada912/pede-ef/releases).

- **Outline-Aware & Merged-Cell Table Extractor (`Tables & Sheets`)**: Detects PDF vector cell outlines & thin divider bars to recover merged cells (`rowspan`/`colspan`), falls back cleanly to alignment/whitespace-valley heuristics on borderless tables, stitches multi-page tables, and exports `.xlsx` (with `<mergeCells>`), CSV, TSV, Markdown, HTML, and JSON.
- **Math Formula Extractor & Editor (`Formulas`)**: Reconstructs fractions, superscripts/subscripts, and math symbols into editable LaTeX with live preview, 7 output formats (`LaTeX`, `MathML`, `Unicode`, `AsciiMath`, `Typst`, `PlainText`, `SVG`), and direct SVG insertion.
- **Dedicated Pop-Out QR & Barcode Studio (`QR & Barcodes`)**: Interactive pop-out studio with **Box Scan Region** on the canvas, templates (`Wi-Fi`, `vCard`, `Email`, `SMS`, `Geo`), colors/transparency, PNG/SVG export, and **14 `rxing` encoder formats**.
- **Unified Panel Chrome, `View / Panels` Placement & Live Previews**: 1-click `L / R / T / B / C / Win` placement buttons with live hover rectangles for active, background-tabbed, floating, and closed panels; full-zoom multi-page rendering, cross-page marquee/lasso selection, `Backspace` delete, and hover/danger highlights on Close & Trash buttons.
- **SFNT Font Viewer + Glyph SVG, Full Visual Styling, Drop-In Mods & Shortcuts Panel**: Inspect font styles/metrics/specimens and copy/save/insert individual glyph SVGs via `ttf-parser`; tweak panel opacities & image backgrounds (`ThemeOpacity`, `ThemeBackgrounds`); drop folder/single-file mods into `mods/` (`midnight-glass`, `quick-workflows`); customize keybindings & mod triggers in **Shortcuts** (`shortcuts.json`).
- **Knowledge Graph (`graphify-out/`) & PolyForm Noncommercial License 1.0.0**: Added a full AST + docs knowledge graph (`graph.json`, `graph.html`, `wiki/index.md`) and transitioned licensing to **PolyForm Noncommercial License 1.0.0** (source-available, open to contributions, non-commercial use only).

---

## Download & Release Editions

Grab the ready-to-run Windows x64 bundles from [**GitHub Releases**](https://github.com/Yada912/pede-ef/releases/latest) — unzip anywhere and launch `pede-ef.exe`. No installer needed.

| Release Archive | Included Files | Best For |
| --- | --- | --- |
| **`pede-ef-v*-windows-x64-portable-full.zip`** *(Recommended)* | `pede-ef.exe`, `pdfium.dll`, `themes/`, `mods/`, `README.md`, `LICENSE`, `NOTICE`, `PORTABLE_QUICKSTART.txt` | Complete desktop workstation: Chrome-grade PDFium rendering, visual object manipulation, tables/formulas/codes studio, themes & mods |
| **`pede-ef-v*-windows-x64-standalone-lite.zip`** | `pede-ef.exe`, `themes/`, `scripts/fetch-pdfium.ps1`, `README.md`, `LICENSE`, `NOTICE`, `PORTABLE_QUICKSTART.txt` | Minimal footprint download, pure-Rust wireframe mode, structural page/image/vector/link/metadata edits, or adding `pdfium.dll` later |
| **`pede-ef-v*-windows-x64-mcp-agent-pack.zip`** | `pede-ef.exe`, `pdfium.dll`, `mcp-config.example.json`, `MCP_AGENT_GUIDE.md`, `README.md`, `LICENSE`, `NOTICE` | Turnkey headless MCP server drop-in for Claude Desktop, Cursor, Windsurf, or Antigravity |
| **`SHA256SUMS.txt`** | Checksums for all release `.zip` archives | Integrity verification (`Get-FileHash`) |

---

## True Portability (Zero-Install, USB-Ready)

`pede-ef` is designed from the ground up to run portably from any folder, USB flash drive, network share, or synced project directory:

- **Zero Installer & Zero OS Pollution**: Does not touch the Windows Registry, requires no admin rights, and writes nothing to `%APPDATA%` or `%LOCALAPPDATA%`.
- **Executable-Relative Asset Resolution (`portable_root()`)**: Wherever `pede-ef.exe` lives, it automatically resolves sibling `pdfium.dll`, `themes/`, `mods/`, `workspace_layout.json`, `display_prefs.json`, and `shortcuts.json` next to the binary — even if you launch a PDF from Windows **"Open With"** or a different working directory.
- **Custom PDFium Override & Graceful Fallback**:
  - Lookup order: `$PEDE_EF_PDFIUM_PATH` -> `<exe_dir>/pdfium.dll` -> `<exe_dir>/vendor/pdfium/pdfium.dll` -> current working directory -> system library -> **built-in Rust wireframe fallback**.
  - Even without `pdfium.dll`, `pede-ef` opens multi-gigabyte PDFs, edits metadata/pages/links/text boxes/images, exports, and serves MCP calls cleanly.
- **Portable Safe Workspaces (`.pedeef`)**: Save work-in-progress edits into a self-contained `.pedeef` project directory containing `manifest.json`, append-only WAL operations (`ops.wal`), snapshots, and atomic recovery.
- **Delete to Uninstall**: Removing the extracted folder removes `pede-ef` completely.

---

## Key Capabilities

### Multi-Document Workspace & Combining
- **Multi-Tab Document Bar**: Open multiple PDFs side-by-side (`+` new tab button), double-click tab titles to rename, drag tabs to reorder or drop them straight into **Combine PDFs**.
- **Live-Synced Combine / Merge**: Combine open edited tabs (pushing unsaved in-memory edits immediately), external `.pdf` files with custom page specs (`3,1,2-4`), and image files (`.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp`) into one PDF in any order.
- **Context-Aware Drag & Drop**: Visual drop overlays guide OS file drops and internal drags across the **Start Canvas**, **Pages** panel, **Clipboard** tab, and **Combine** modal.

### Visual Canvas, Multi-View & Direct Editing
- **Command Search & Guided Onboarding**: Press `Ctrl+K` or type in the ribbon search box next to `View / Panels` to execute any tool or panel action; open the categorized **User Guide & Examples** modal at startup or from **Help**.
- **Multi-View Splits, Rulers & 1:1 Scale**: Split documents into Side-by-Side, Top-Bottom, or Quad resizable views with Vertical, Horizontal, or custom-column Grid page layouts; toggle 4-edge rulers (`mm`/`cm`/`in`/`pt`/`px`), click **1:1 Real Size** zoom calibrated to your monitor's physical PPI, and measure point-to-point distances (`M`) in the **Measurements** panel.
- **Smart Selection**:
  - **Box Select** & **Freehand Lasso Select** start cleanly from anywhere on or around the page (full-page background vector fills are automatically skipped in normal selection so they never hijack drags).
  - **Select Similar**: Select matching images, exact text content, identical text formatting, or matching fill/stroke color.
  - **`Shift` Multi-Select** & instant **`Esc`** / empty-space click deselection.
- **Direct Transform & Layer Controls**:
  - 8 resize handles (corner proportional locking with `Shift` or lock toggle) + outer-corner rotation handles (`Shift` snaps in 15° steps).
  - **Layers Panel**: Reverse Z-order stack with drag-to-reorder, `]` / `[` / `Ctrl+]` / `Ctrl+[` shortcuts, inline editable `X`/`Y` positions, and preserved clip paths & object paint across moves and reorders.
  - Alignment buttons + shortcuts (`Alt + W/A/S/D/H/V`), horizontal/vertical flips (`Shift + H/V`), keyboard nudging, and live numeric scrubber fields that evaluate math expressions (e.g. `120 + 48`, `595 * 0.5`).
  - Editing tools automatically return to **Select** when an action finishes.
- **3-Mode OCR, Box OCR & Multi-Page Find & Replace (`Ctrl+F`)**:
  - Run **Approximate Font**, **Vector/Raster Synthesized `.ttf`**, or **Cropped Scan Glyphs** OCR with pre-OCR image enhancement, or drag a **Box OCR** capture region and marquee-select detected words to copy cleanly.
  - Search and replace text, font styles, colors, vectors, or images across filtered pages in the floating-by-default **Find & Replace** panel.
- **Customizable Watermarks**: Overlay or place behind content any text or image watermark with live preview, adjustable scale, rotation, `/ExtGState` opacity, anchor offsets, or staggered tiled grids.
- **Clipboard Tab & History Inspector**: Drag or copy (`Ctrl+C`/`X`/`V`) PDF objects, external images, or text snippets into the persistent **Clipboard** panel and drop them onto any page; inspect and jump through snapshots in the **History** panel.
- **11 Vector Shapes, Pure-Rust SVG Import & QR/Barcode Scanning**: Insert 11 parametric vector shapes with fill/stroke styling, import `.svg` paths natively, recolor existing vectors individually or across selections, extract raw/transparent/white-background embedded images, and right-click images to decode QR codes and 1D/2D barcodes (`rxing`).

### Deep PDF Manipulation & Extraction
- **Page Organizer & Page-to-Image Export**: Drag-and-drop page reordering, multi-select with `Shift`/`Ctrl`, rotate `±90°`/`180°`, Portrait/Landscape toggle, `A4`/`Letter`/`Legal`/`A3`/`A5`/`Tabloid` or inline **Custom** paper dimensions (`mm`/`pt`/`cm`/`in`, `↔ Swap`, `From Page`, `ResizeMode`), duplicate, extract to PDF/tab/image (`PNG`, `JPEG`, `WebP`, `BMP`, `TIFF`, `ICO`, `TGA` @ `150`/`300`/`600` DPI), insert blank/image pages, and right-click context menus.
- **Lossless Images**: Inspect image pixel dimensions & encoding, copy RGBA bitmaps to the OS clipboard, extract raw original embedded streams (`.jpg`, `.jp2`, `.png`), or add/re-place/remove images.
- **Vectors to SVG**: Select any PDF vector path and copy or export it directly as clean `.svg`.
- **Fonts, SFNT Viewer & Searcher Handoff Pack**: Inspect glyph/language coverage, view variant styles (`Regular`/`Bold`/`Italic`) and multi-size specimen waterfalls (`ttf-parser`), copy/save/insert individual glyph `.svg` paths via right-click, extract embedded `.ttf`/`.otf` binaries, or generate a complete Font Searcher Handoff folder (binaries + high-res PNG/SVG specimen templates + HTML/JSON report).
- **Spreadsheet / Table & Formula Extractors**: Extract outline-aware & merged-cell tables (`colspan`/`rowspan`) or layout-inferred tables across multi-page ranges into editable spreadsheet tabs (`.xlsx`, CSV, TSV, Markdown, HTML, JSON), and reconstruct math formulas into editable LaTeX, MathML, Typst, AsciiMath, Unicode, PlainText, or SVG.
- **Pop-Out QR & Barcode Studio**: Scan PDF images or arbitrary drawn canvas regions (**Box Scan Region**) and generate 14 barcode/2D formats (`QR Code`, `Aztec`, `Data Matrix`, `PDF417`, `Code 128`, `Code 39`, `Code 93`, `Codabar`, `EAN-13`, `EAN-8`, `UPC-A`, `UPC-E`, `ITF`, `Telepen`) with templates (`Wi-Fi`, `vCard`, `Email`, `SMS`, `Geo`), PNG/SVG export, and direct page placement.
- **Hyperlinks, Signatures, Extended Metadata & Previous Versions**: Full CRUD on embedded URI / GoToPage hyperlinks; typed, freehand-drawn, or image-stamped signatures + AcroForm `/FT /Sig` inspection/removal + Catalog `/Perms /DocMDP`; edit Info + XMP + Catalog attributes, OS file timestamps/attributes, filename, owner, inspect/recover incremental `%%EOF` historical revisions, and track **Current vs. Potential Size** live in the footer.

### N-Up, 2-Sided & Fixed-Margin Cut Printing (`Ctrl+P`)
- **N-Up Sheet Packing**: Quick presets (`1-Up`, `2-Up`, `4-Up`, `6-Up`, `9-Up`, `16-Up`) or custom `Cols × Rows` (`1..=8`), independent horizontal & vertical gap controls (`H Gap` / `V Gap` in mm), 4 N-Up fill orders, and optional cell cut borders.
- **Customizable 2-Sided (Duplex) Printing**:
  - Supports **1-Sided**, **Auto 2-Sided (Long Edge / Short Edge)**, and **Manual 2-Sided (Long Edge / Short Edge)** with separate **`Step 1: Print Front`** and **`Step 2: Print Back`** buttons.
  - Customize back-side angle (`Auto` / `0°` / `180°`), back-column mirroring (aligns back N-Up cells behind matching front cells), and X/Y millimeter registration offsets.
- **Clear Print Guide & Cut Margin Preview**: Live visual preview shows Front vs. Back layout, N-Up cells, hardware/custom printer margins, and red shaded overflow regions that will be clipped when printed.

### Flexible & Safe Saving
- **`Ctrl+S` Save Options**: Choose clearly between:
  1. **Save Changes to Current File (In-Place)** — safely releases Windows read-only memory mapping before atomically replacing the opened PDF.
  2. **Save as New Duplicate File & Switch** (`Ctrl+Shift+S`) — writes your edits to a new copy and immediately switches the active tab and handle to that new file.
- **Export Modes**: `OriginalContextIncremental` (fast incremental update preserving surrounding structure on multi-gigabyte PDFs) or `CleanRepack`.

---

## How It Works (Architecture)

```mermaid
flowchart LR
    CLI["pede-ef-app<br/>GUI or --mcp CLI"] --> UI["pede-ef-ui<br/>eframe / egui + egui_dock + Win32 GDI Print"]
    CLI --> MCP["pede-ef-mcp<br/>rmcp stdio Server (49 Tools)"]
    UI --> CORE["pede-ef-core<br/>memmap2 + lopdf + WAL + Incremental Export"]
    MCP --> CORE
    MCP --> RENDER
    UI --> RENDER["pede-ef-render<br/>PDFium / Wireframe + 3-Mode OCR + LRU Cache"]
    UI --> API["pede-ef-plugin-api<br/>ThemeSpec JSON + ModManifest"]
```

| Crate | Responsibility |
| --- | --- |
| `crates/pede-ef-core` | Zero-copy `memmap2` file opening, lazy structural & page tree parsing, atomic writes, `.pedeef` WAL workspaces, Undo/Redo snapshots, SVG import, outline/merged-cell & layout tables + `.xlsx`, math formulas, 14-format `rxing` QR/barcodes, `ttf-parser` glyph SVG, page/merge/image/vector/font/text/link/signature/metadata ops, incremental & clean export |
| `crates/pede-ef-render` | Hybrid renderer dynamically binding `pdfium.dll` (clip-preserving transforms, paint-preserving Z-order reorders, original-font editing, 11 shapes), 3-mode OCR + `glyph_font` + `glyph_atlas`, pure-Rust wireframe fallback, and bounded-RAM worker cache |
| `crates/pede-ef-mcp` | Official `rmcp` MCP stdio server exposing 49 token-optimized tools with persistent session pooling (`pdf_open` -> batch/edits -> `pdf_export` -> `pdf_close`) |
| `crates/pede-ef-plugin-api` | Full Theme schema (`ThemeSpec`, `ThemeOpacity`, `ThemeBackgrounds`), hex color parsing, folder + single-file `ModManifest` discovery (`mods/`), `ModShortcutHook`, `ModActionPipeline`, `CommandRegistry`, and panel/extension traits |
| `crates/pede-ef-ui` | Hardware-accelerated IDE workspace, `View / Panels` 1-click placement & live screen previews, 4-side docking + OS pop-out windows, hot-reload JSON theming & image backgrounds, full-zoom multi-page & cross-page selection, Tables/Formulas/Codes/Shortcuts/Font Viewer panels, and N-Up/duplex Windows print engine |
| `crates/pede-ef-app` | Single binary entrypoint (`pede-ef.exe`) supporting GUI file/theme flags and headless `--mcp` mode |

---

## How to Use It

### CLI Options

```powershell
# Launch the GUI start workspace
.\pede-ef.exe

# Open a PDF or .pedeef workspace directly with the light theme
.\pede-ef.exe C:\docs\manual.pdf --theme themes\light.json

# Run as a headless stdio MCP server
.\pede-ef.exe --mcp

# Show CLI flags and version
.\pede-ef.exe --help
```

### Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + O` | Open PDF in a new tab |
| `Ctrl + S` | Open **Save** modal (In-Place vs. New Duplicate & Switch) |
| `Ctrl + Shift + S` | Save as New Duplicate Copy & Switch Active File |
| `Ctrl + P` | Open **Print Setup** (N-Up, 2-Sided & Fixed-Margin Cut Preview) |
| `Ctrl + Z` / `Ctrl + Y` | Undo / Redo |
| `Ctrl + K` / `Ctrl + F` | Focus Ribbon Command Search / Open **Find & Replace** |
| `Ctrl + C` / `Ctrl + V` / `Ctrl + D` | Copy selection to Clipboard tab / Paste / Duplicate selection |
| `Ctrl + Alt + C` / `Ctrl + Alt + V` | Copy / Paste text formatting |
| `Ctrl + Mouse Wheel` | Smooth pointer-anchored zoom |
| `Alt + W / A / S / D / H / V` | Align selection (Top / Left / Bottom / Right / Center H / Center V) |
| `Shift + H` / `Shift + V` | Flip selection Horizontally / Vertically |
| `Arrow` / `Shift + Arrow` | Nudge selected objects by 1 pt / 10 pt |
| `]` / `[` | Bring selection to Front / Send to Back |
| `Ctrl + ]` / `Ctrl + [` | Bring selection Forward / Send Backward |
| `Ctrl + A` / `Enter` | Select all objects / Edit selected text inline |
| `Shift + 1` / `Shift + 0` | Zoom to Fit page / Reset Zoom to 100% |
| `Del` / `Backspace` | Delete selected object(s) |
| `Esc` | Cancel active drag/marquee/edit and deselect |
| `V / H / M / T / B / R / I / K / S` | Tool switcher (Select, Pan, Measure, Edit Text, Text Box, Shape, Image, Link, Sign) — customizable in **Shortcuts** panel |

---

## MCP Server Integration (AI Agents)

Point any MCP-compatible client (Claude Desktop, Cursor, Windsurf, Antigravity, etc.) at your portable `pede-ef.exe --mcp`:

```json
{
  "mcpServers": {
    "pede-ef": {
      "command": "C:\\Tools\\pede-ef\\pede-ef.exe",
      "args": ["--mcp"]
    }
  }
}
```

Diagnostics are printed exclusively to `stderr` so `stdout` remains clean for JSON-RPC frames.

### All 49 MCP Tools

- **Session, Guide & Batch**: `pdf_open`, `pdf_close`, `pdf_inspect`, `pdf_export`, `pdf_batch`, `pdf_project_save`, `pdf_project_load`, `pdf_guide`
- **Pages, Merge & Image Export**: `pdf_merge`, `pdf_reorder_pages`, `pdf_delete_pages`, `pdf_extract_pages`, `pdf_rotate_pages`, `pdf_set_orientation`, `pdf_resize_pages`, `pdf_export_page_image`
- **Search & Replace**: `pdf_inspect_visual`, `pdf_find`, `pdf_replace`
- **Design, Shapes, SVG & Layers**: `pdf_add_shape`, `pdf_add_svg`, `pdf_add_watermark`, `pdf_transform_objects`, `pdf_reorder_layers`
- **Images & Vectors**: `pdf_list_images`, `pdf_extract_image`, `pdf_extract_image_mode`, `pdf_add_image`, `pdf_remove_image`, `pdf_images_to_pages`, `pdf_list_vectors`, `pdf_extract_vector_svg`
- **OCR, Codes, Measure, Fonts & Text**: `pdf_ocr_page`, `pdf_scan_codes`, `pdf_measure`, `pdf_inspect_fonts`, `pdf_generate_font_set`, `pdf_extract_font`, `pdf_change_text_font`, `pdf_list_text`, `pdf_edit_text`, `pdf_add_text_box`
- **Links, Signatures & Metadata**: `pdf_list_links`, `pdf_add_link`, `pdf_edit_link`, `pdf_remove_link`, `pdf_add_signature`, `pdf_get_metadata`, `pdf_set_metadata`

> **In-app MCP Guide & AI Playbook**: Open the **MCP Guide** tab inside `pede-ef` (or **Help -> MCP Server Setup...**) to copy client JSON and run a live `--mcp` self-test, and see [docs/MCP_AGENT_GUIDE.md](docs/MCP_AGENT_GUIDE.md) for token-saving rules.

> **Tip for large files**: Call `pdf_open` once to memory-map the PDF into a named session, perform multi-step page/object edits against that session ID, then finalize with `pdf_export` and `pdf_close`.

---

## Building from Source & Creating Releases

### 1. Prerequisites
- Rust stable toolchain (2024 edition). On Windows, either `x86_64-pc-windows-msvc` or `x86_64-pc-windows-gnu` (`.cargo/config.toml` statically links GNU runtime libraries via `-C link-self-contained=yes` for zero external MinGW DLL dependencies).
- PowerShell (`scripts/fetch-pdfium.ps1` downloads `pdfium.dll` into `vendor/pdfium/`).

### 2. Fetch PDFium, Test & Build
```powershell
.\scripts\fetch-pdfium.ps1
cargo test --workspace
cargo build --release -p pede-ef-app
```

### 3. Generate Portable Release Archives
```powershell
.\scripts\package-release.ps1 -Version "0.4.0"
```
This outputs `pede-ef-v0.4.0-windows-x64-portable-full.zip`, `pede-ef-v0.4.0-windows-x64-standalone-lite.zip`, `pede-ef-v0.4.0-windows-x64-mcp-agent-pack.zip`, and `SHA256SUMS.txt` into `dist/`.

---

## Customization: Themes, Mods & Shortcuts

- **Hot-Reload Themes & Full Visual Styling**: Built-in themes live in `themes/dark.json` and `themes/light.json`. Drop a custom JSON theme into `themes/` (or customize live in **Preferences** -> Colors, Metrics, Opacity sliders, and Panel/Canvas Background Images with `Cover`/`Contain`/`Tile`/`Stretch` + scrim) — edits reload automatically while running.
- **Drop-In Mods**: Drop folder mods (`mods/<id>/mod.json`) or single-file manifests (`mods/*.json`) into `mods/` to bundle JSON themes, panel background images, custom shortcut hooks (`ModShortcutHook`), and multi-step action pipelines (`ModActionPipeline`), with live `Rescan Mods` & enable/disable toggles in **Preferences**. See [mods/README.md](mods/README.md).
- **Custom Keyboard Shortcuts**: Open **View / Panels -> Shortcuts** to rebind built-in actions, attach new key chords to commands or mod pipelines, check conflicts live, and save to `shortcuts.json`.
- **Layout Portability & Placement Preview**: Hover any panel (active, tabbed, floating, or closed) inside **View / Panels** to highlight its rectangle on screen, click `L / R / T / B / C / Win` to set or move its dock edge/pop-out window (`display_prefs.json`), and persist custom splits in `workspace_layout.json`.

---

## Knowledge Graph & AI Contributor Guide

To keep contributor & AI-agent onboarding fast and low-token, `pede-ef` ships a persistent `graphify` knowledge graph under [`graphify-out/`](graphify-out/GRAPH_REPORT.md):

- **Human/Agent Entrypoints**:
  - Browse community articles starting at [`graphify-out/wiki/index.md`](graphify-out/wiki/index.md).
  - Open [`graphify-out/graph.html`](graphify-out/graph.html) directly in any browser for an interactive architecture map.
  - Read [`AGENTS.md`](AGENTS.md), [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), and [`docs/MCP_AGENT_GUIDE.md`](docs/MCP_AGENT_GUIDE.md) before broad code searches.
- **CLI Queries & Maintenance**:
  ```powershell
  graphify query "table extraction"
  graphify god-nodes --top 10
  graphify update .   # AST-only incremental refresh after editing source files
  ```

---

## Contributing & License

Public source — **anyone is welcome to inspect, learn from, test, fork for non-commercial projects, and contribute pull requests, themes, or mods!** Read [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md) before opening a pull request.

- **AI-Assisted Development**: High-signal repository maps, invariants, knowledge-graph commands, and fast per-crate verification workflows live in [AGENTS.md](AGENTS.md), [CLAUDE.md](CLAUDE.md), [.github/copilot-instructions.md](.github/copilot-instructions.md), [.cursor/rules/pede-ef.mdc](.cursor/rules/pede-ef.mdc), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), and [docs/MCP_AGENT_GUIDE.md](docs/MCP_AGENT_GUIDE.md).

### License (Non-Commercial Source-Available)

Licensed under the [**PolyForm Noncommercial License 1.0.0**](LICENSE) (see also [NOTICE](NOTICE)):
- **Permitted**: Personal, research, educational, charity, public-institution, and non-commercial use, modification, redistribution, and community contributions.
- **Not Permitted**: Commercial use (use by a business or for commercial advantage/revenue) without a separate written commercial license from the copyright holder (`Yada912`).
- By submitting a contribution (pull request, issue patch, theme, or mod), you agree that your contribution is licensed under these same terms.
