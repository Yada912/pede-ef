<p align="center">
  <img src="PeDe-eF%20logo.svg" alt="pede-ef logo" width="220" />
</p>

<h1 align="center">pede-ef — Portable Rust PDF Editor & MCP Server</h1>

<p align="center">
  High-performance, zero-install PDF editor, visual manipulator, 3-mode OCR & watermark workstation, calibrated ruler & measurement studio, N-Up/duplex print suite, and 49-tool Model Context Protocol (MCP) server engineered in Rust for gigabyte-scale, multi-thousand-page PDFs.
</p>

<p align="center">
  <a href="https://github.com/Yada912/pede-ef/releases/latest"><img src="https://img.shields.io/github/v/release/Yada912/pede-ef?include_prereleases&style=flat-square" alt="Latest Release" /></a>
  <a href="https://github.com/Yada912/pede-ef/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Yada912/pede-ef/ci.yml?branch=main&style=flat-square&label=CI" alt="CI Status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange?style=flat-square" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/platform-Windows%20x64%20(Portable)-0078D6?style=flat-square" alt="Windows Portable" />
</p>

---

## Table of Contents

1. [What Is pede-ef?](#what-is-pede-ef)
2. [What's New in v0.3.0 (Changelog)](#whats-new-in-v030-changelog)
3. [Download & Release Editions](#download--release-editions)
4. [True Portability (Zero-Install, USB-Ready)](#true-portability-zero-install-usb-ready)
5. [Key Capabilities](#key-capabilities)
6. [How It Works (Architecture)](#how-it-works-architecture)
7. [How to Use It](#how-to-use-it)
8. [MCP Server Integration (AI Agents)](#mcp-server-integration-ai-agents)
9. [Building from Source & Creating Releases](#building-from-source--creating-releases)
10. [Customization: Themes & Mods](#customization-themes--mods)
11. [Contributing & License](#contributing--license)

---

## What Is pede-ef?

**pede-ef** (`pede-ef - pdf editor`) is an open-source, self-contained Rust desktop PDF suite and headless automation engine built for people who want **Figma-style precision**, **IDE dockability**, **raw structural PDF control**, and **AI-agent interoperability** without bloat, installers, or cloud subscriptions.

Unlike browser-based or Electron PDF tools that load entire documents into RAM twice over, `pede-ef` maps files directly from disk via zero-copy `memmap2`, indexes pages lazily, caches rasterized tiles inside a strict byte-budgeted LRU worker, and defers structural `lopdf` reparses until exports or deep inspection require them.

---

## What's New in v0.3.0 (Changelog)

> Full release history lives in [CHANGELOG.md](CHANGELOG.md) and on [GitHub Releases](https://github.com/Yada912/pede-ef/releases).

- **Ribbon Command Search (`Ctrl+K`), Startup User Guide & About Dialog**: Search and launch any tool, panel, OCR mode, alignment, layout, or help dialog from the top menu bar; explore guided examples in the startup User Guide (toggleable on/off) and About modal.
- **3-Mode OCR Overhaul & Box OCR Drag-Box Selection**: Pre-OCR upscaling/contrast/sharpen pipeline, improved vector/raster `.ttf` glyph synthesis with missing-glyph fallback, seamless 4-edge bilinear background cloning and baseline glyph composition for Cropped Scan Glyphs, plus drag-box marquee word selection inside Box OCR regions.
- **4-Edge Calibrated Rulers, 1:1 Real Size Scale & Measurements Panel**: Multi-unit rulers (`mm`/`cm`/`in`/`pt`/`px`), point-to-point distance measurement (`M`), Win32 physical PPI detection + 50 mm visual ruler calibration bar, and Measurement inspection/object alignment.
- **Multi-View Splits, Custom Grid Layouts, Find & Replace (`Ctrl+F`) & Font Viewer**: Resizable Side-by-Side / Top-Bottom / Quad splits, aspect-preserving page grids, drag-pages-to-view, multi-page Find & Replace across text/fonts/colors/vectors/images, and a browsable Font Viewer + grouped font picker.
- **11 Vector Shapes, Pure-Rust SVG Importer, 3-Mode Image Extraction & QR/Barcode Scanning**: Add 11 vector shapes, import `.svg` paths natively, extract raw/transparent/white-background images recursively, scan QR and 1D/2D barcodes (`rxing`), and transform/reorder layers without clip-cropping or color bleed.
- **49 MCP Tools & AI Dev Docs**: 12 new token-optimized MCP tools (`pdf_guide`, `pdf_batch`, `pdf_find`, `pdf_replace`, `pdf_inspect_visual`, `pdf_add_shape`, `pdf_add_svg`, `pdf_transform_objects`, `pdf_extract_image_mode`, `pdf_change_text_font`, `pdf_scan_codes`, `pdf_measure`) plus `AGENTS.md`, `CLAUDE.md`, `.github/copilot-instructions.md`, `.cursor/rules/pede-ef.mdc`, and `docs/`.

---

## Download & Release Editions

Grab the ready-to-run Windows x64 bundles from [**GitHub Releases**](https://github.com/Yada912/pede-ef/releases/latest) — unzip anywhere and launch `pede-ef.exe`. No installer needed.

| Release Archive | Included Files | Best For |
| --- | --- | --- |
| **`pede-ef-v*-windows-x64-portable-full.zip`** *(Recommended)* | `pede-ef.exe`, `pdfium.dll`, `themes/`, `mods/`, `README.md`, `LICENSE`, `PORTABLE_QUICKSTART.txt` | Complete desktop workstation: Chrome-grade PDFium rendering, visual object manipulation, font editing, N-Up/duplex printing, themes & mods |
| **`pede-ef-v*-windows-x64-standalone-lite.zip`** | `pede-ef.exe`, `themes/`, `scripts/fetch-pdfium.ps1`, `README.md`, `LICENSE`, `PORTABLE_QUICKSTART.txt` | Minimal footprint download, pure-Rust wireframe mode, structural page/image/vector/link/metadata edits, or adding `pdfium.dll` later |
| **`pede-ef-v*-windows-x64-mcp-agent-pack.zip`** | `pede-ef.exe`, `pdfium.dll`, `mcp-config.example.json`, `README.md`, `LICENSE` | Turnkey headless MCP server drop-in for Claude Desktop, Cursor, Windsurf, or Antigravity |
| **`SHA256SUMS.txt`** | Checksums for all release `.zip` archives | Integrity verification (`Get-FileHash`) |

---

## True Portability (Zero-Install, USB-Ready)

`pede-ef` is designed from the ground up to run portably from any folder, USB flash drive, network share, or synced project directory:

- **Zero Installer & Zero OS Pollution**: Does not touch the Windows Registry, requires no admin rights, and writes nothing to `%APPDATA%` or `%LOCALAPPDATA%`.
- **Executable-Relative Asset Resolution (`portable_root()`)**: Wherever `pede-ef.exe` lives, it automatically resolves sibling `pdfium.dll`, `themes/`, `mods/`, and `workspace_layout.json` next to the binary — even if you launch a PDF from Windows **"Open With"** or a different working directory.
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
- **Fonts & Font Searcher Handoff Pack**: Inspect glyph/language coverage (`Latin`, etc.), extract extractable embedded `.ttf`/`.otf` binaries, or generate a complete Font Searcher Handoff folder (binaries + high-res PNG/SVG specimen templates + HTML/JSON report).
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
| `crates/pede-ef-core` | Zero-copy `memmap2` file opening, lazy structural & page tree parsing, atomic writes, `.pedeef` WAL workspaces, Undo/Redo snapshots, SVG import, QR/barcode decoding (`rxing`), page/merge/image/vector/font/text/link/signature/metadata operations, incremental & clean export |
| `crates/pede-ef-render` | Hybrid renderer dynamically binding `pdfium.dll` (clip-preserving transforms, paint-preserving Z-order reorders, original-font editing, 11 shapes), 3-mode OCR + `glyph_font` + `glyph_atlas`, pure-Rust wireframe fallback, and bounded-RAM worker cache |
| `crates/pede-ef-mcp` | Official `rmcp` MCP stdio server exposing 49 token-optimized tools with persistent session pooling (`pdf_open` -> batch/edits -> `pdf_export` -> `pdf_close`) |
| `crates/pede-ef-plugin-api` | Theme schema (`ThemeSpec`), hex color parsing, `ModManifest` discovery (`mods/<id>/mod.json`), `CommandRegistry`, and panel/extension traits |
| `crates/pede-ef-ui` | Hardware-accelerated IDE workspace, 4-side docking + OS pop-out windows, hot-reload JSON theming, smooth cached viewport + debounced zoom, Box/Lasso/Handle canvas, N-Up/duplex Windows print engine |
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
| `Del` | Delete selected object(s) |
| `Esc` | Cancel active drag/marquee/edit and deselect |
| `V / H / M / T / B / R / I / K / S` | Tool switcher (Select, Pan, Measure, Edit Text, Text Box, Shape, Image, Link, Sign) |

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
.\scripts\package-release.ps1 -Version "0.3.0"
```
This outputs `pede-ef-v0.3.0-windows-x64-portable-full.zip`, `pede-ef-v0.3.0-windows-x64-standalone-lite.zip`, `pede-ef-v0.3.0-windows-x64-mcp-agent-pack.zip`, and `SHA256SUMS.txt` into `dist/`.

---

## Customization: Themes & Mods

- **Hot-Reload Themes**: Built-in themes live in `themes/dark.json` and `themes/light.json`. Drop a custom JSON theme into `themes/` (or launch with `--theme my-theme.json`) to customize every color, spacing value, UI font family/size, and zoom curve — edits reload automatically while running.
- **Modular Extensions**: Drop custom theme packs and action manifests into `mods/<id>/mod.json`. See [mods/README.md](mods/README.md).
- **Layout Portability**: Arrange panels on any of the 4 dock edges or pop them into separate OS windows; your layout persists in `workspace_layout.json` next to `pede-ef.exe`.

---

## Contributing & License

Contributions, bug reports, themes, and mods are welcome! Read [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md) before opening a pull request.

- **AI-Assisted Development**: High-signal repository maps, invariants, and fast per-crate verification workflows live in [AGENTS.md](AGENTS.md), [CLAUDE.md](CLAUDE.md), [.github/copilot-instructions.md](.github/copilot-instructions.md), [.cursor/rules/pede-ef.mdc](.cursor/rules/pede-ef.mdc), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), and [docs/MCP_AGENT_GUIDE.md](docs/MCP_AGENT_GUIDE.md).

Licensed under the [MIT License](LICENSE).
