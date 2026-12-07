<p align="center">
  <img src="PeDe-eF%20logo.svg" alt="pede-ef logo" width="220" />
</p>

<h1 align="center">pede-ef — Portable Rust PDF Editor & MCP Server</h1>

<p align="center">
  High-performance, zero-install PDF editor, visual manipulator, N-Up/duplex print workstation, and 33-tool Model Context Protocol (MCP) server engineered in Rust for gigabyte-scale, multi-thousand-page PDFs.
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
2. [Download & Release Editions](#download--release-editions)
3. [True Portability (Zero-Install, USB-Ready)](#true-portability-zero-install-usb-ready)
4. [Key Capabilities](#key-capabilities)
5. [How It Works (Architecture)](#how-it-works-architecture)
6. [How to Use It](#how-to-use-it)
7. [MCP Server Integration (AI Agents)](#mcp-server-integration-ai-agents)
8. [Building from Source & Creating Releases](#building-from-source--creating-releases)
9. [Customization: Themes & Mods](#customization-themes--mods)
10. [Contributing & License](#contributing--license)

---

## What Is pede-ef?

**pede-ef** (`pede-ef - pdf editor`) is an open-source, self-contained Rust desktop PDF suite and headless automation engine built for people who want **Figma-style precision**, **IDE dockability**, **raw structural PDF control**, and **AI-agent interoperability** without bloat, installers, or cloud subscriptions.

Unlike browser-based or Electron PDF tools that load entire documents into RAM twice over, `pede-ef` maps files directly from disk via zero-copy `memmap2`, indexes pages lazily, caches rasterized tiles inside a strict byte-budgeted LRU worker, and defers structural `lopdf` reparses until exports or deep inspection require them.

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

### Figma-Style Visual Canvas & Editing
- **Smart Selection**:
  - **Box Select** & **Freehand Lasso Select** start cleanly from anywhere on or around the page (full-page background vector fills are automatically skipped in normal selection so they never hijack drags).
  - **Select Similar**: Select matching images, exact text content, identical text formatting, or matching fill/stroke color.
  - **`Shift` Multi-Select** & instant **`Esc`** / empty-space click deselection.
- **Figma Transform Controls**:
  - 8 resize handles (corner proportional locking with `Shift` or lock toggle) + outer-corner rotation handles (`Shift` snaps in 15° steps).
  - Alignment buttons + shortcuts (`Alt + W/A/S/D/H/V`), horizontal/vertical flips (`Shift + H/V`), keyboard nudging, and live Figma-style numeric scrubber fields that evaluate math expressions (e.g. `120 + 48`, `595 * 0.5`).
- **Inline Text Editing in Original Font**: Double-click or use the **Edit Text** tool to edit existing PDF text directly in its embedded font (substituting missing subset glyphs cleanly and reporting them).
- **Clipboard Tab & History Inspector**: Drag or copy PDF objects, external images, or text snippets into the persistent **Clipboard** panel and drop them onto any page; inspect and jump through snapshots in the **History** panel.
- **Vector Styling & Shape Creation**: Insert rectangles, ellipses, lines, and arrows, or recolor existing vector fills and strokes individually or across multi-object selections.

### Deep PDF Manipulation & Extraction
- **Page Organizer**: Drag-and-drop page reordering, multi-select with `Shift`/`Ctrl`, rotate `±90°`/`180°`, Portrait/Landscape toggle, A4/Letter/Legal/A3/A5/Tabloid/Custom resize, duplicate, extract to new file or tab, insert blank/image pages, and right-click context menus.
- **Lossless Images**: Inspect image pixel dimensions & encoding, copy RGBA bitmaps to the OS clipboard, extract raw original embedded streams (`.jpg`, `.jp2`, `.png`), or add/re-place/remove images.
- **Vectors to SVG**: Select any PDF vector path and copy or export it directly as clean `.svg`.
- **Fonts & Font Searcher Handoff Pack**: Inspect glyph/language coverage (`Latin`, etc.), extract extractable embedded `.ttf`/`.otf` binaries, or generate a complete Font Searcher Handoff folder (binaries + high-res PNG/SVG specimen templates + HTML/JSON report).
- **Hyperlinks, Signatures & Metadata**: Full CRUD on embedded URI / GoToPage hyperlinks; typed, freehand-drawn, or image-stamped visual signatures + AcroForm fields; edit Info dictionary + XMP metadata (`write_metadata`).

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
    CLI --> MCP["pede-ef-mcp<br/>rmcp stdio Server (33 Tools)"]
    UI --> CORE["pede-ef-core<br/>memmap2 + lopdf + WAL + Incremental Export"]
    MCP --> CORE
    UI --> RENDER["pede-ef-render<br/>PDFium / Wireframe + LRU Cache + Async Worker"]
    UI --> API["pede-ef-plugin-api<br/>ThemeSpec JSON + ModManifest"]
```

| Crate | Responsibility |
| --- | --- |
| `crates/pede-ef-core` | Zero-copy `memmap2` file opening, lazy structural & page tree parsing, atomic writes, `.pedeef` WAL workspaces, Undo/Redo snapshots, page/merge/image/vector/font/text/link/signature/metadata operations, incremental & clean export |
| `crates/pede-ef-render` | Hybrid renderer dynamically binding `pdfium.dll` (page/tile/thumbnail rendering, visual object inspection, original-font inline editing, Figma transforms & vector styling) with pure-Rust wireframe fallback and bounded-RAM worker cache |
| `crates/pede-ef-mcp` | Official `rmcp` MCP stdio server exposing 33 structured tools with persistent session pooling (`pdf_open` -> edits -> `pdf_export` -> `pdf_close`) |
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
| `Ctrl + C` / `Ctrl + V` / `Ctrl + D` | Copy selection to Clipboard tab / Paste / Duplicate selection |
| `Ctrl + Alt + C` / `Ctrl + Alt + V` | Copy / Paste text formatting |
| `Ctrl + Mouse Wheel` | Smooth pointer-anchored zoom |
| `Alt + W / A / S / D / H / V` | Align selection (Top / Left / Bottom / Right / Center H / Center V) |
| `Shift + H` / `Shift + V` | Flip selection Horizontally / Vertically |
| `Arrow` / `Shift + Arrow` | Nudge selected objects by 1 pt / 10 pt |
| `Del` | Delete selected object(s) |
| `Esc` | Cancel active drag/marquee/edit and deselect |
| `V / H / T / B / R / I / K / S` | Tool switcher (Select, Pan, Edit Text, Text Box, Shape, Image, Link, Sign) |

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

### All 33 MCP Tools

- **Session & Core**: `pdf_open`, `pdf_close`, `pdf_inspect`, `pdf_export`, `pdf_project_save`, `pdf_project_load`
- **Pages & Merge**: `pdf_merge`, `pdf_reorder_pages`, `pdf_delete_pages`, `pdf_extract_pages`, `pdf_rotate_pages`, `pdf_set_orientation`, `pdf_resize_pages`
- **Images & Vectors**: `pdf_list_images`, `pdf_extract_image`, `pdf_add_image`, `pdf_remove_image`, `pdf_images_to_pages`, `pdf_list_vectors`, `pdf_extract_vector_svg`
- **Fonts & Text**: `pdf_inspect_fonts`, `pdf_generate_font_set`, `pdf_extract_font`, `pdf_list_text`, `pdf_edit_text`, `pdf_add_text_box`
- **Links, Signatures & Metadata**: `pdf_list_links`, `pdf_add_link`, `pdf_edit_link`, `pdf_remove_link`, `pdf_add_signature`, `pdf_get_metadata`, `pdf_set_metadata`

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
.\scripts\package-release.ps1 -Version "0.1.0"
```
This outputs `pede-ef-v0.1.0-windows-x64-portable-full.zip`, `pede-ef-v0.1.0-windows-x64-standalone-lite.zip`, `pede-ef-v0.1.0-windows-x64-mcp-agent-pack.zip`, and `SHA256SUMS.txt` into `dist/`.

---

## Customization: Themes & Mods

- **Hot-Reload Themes**: Built-in themes live in `themes/dark.json` and `themes/light.json`. Drop a custom JSON theme into `themes/` (or launch with `--theme my-theme.json`) to customize every color, spacing value, UI font family/size, and zoom curve — edits reload automatically while running.
- **Modular Extensions**: Drop custom theme packs and action manifests into `mods/<id>/mod.json`. See [mods/README.md](mods/README.md).
- **Layout Portability**: Arrange panels on any of the 4 dock edges or pop them into separate OS windows; your layout persists in `workspace_layout.json` next to `pede-ef.exe`.

---

## Contributing & License

Contributions, bug reports, themes, and mods are welcome! Read [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md) before opening a pull request.

Licensed under the [MIT License](LICENSE).
