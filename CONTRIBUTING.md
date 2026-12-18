# Contributing to pede-ef

Thank you for helping make **pede-ef** faster, more portable, and more capable!

## Prerequisites (Windows)

1. Install **Rust** (stable toolchain, 2024 edition).
   - Either MSVC (`stable-x86_64-pc-windows-msvc` with Visual Studio Build Tools) or GNU (`stable-x86_64-pc-windows-gnu` with MSYS2 UCRT64 `windres`/`binutils`).
2. Fetch the PDFium shared library for full Chrome-grade PDF rendering and object-level visual editing:
   ```powershell
   .\scripts\fetch-pdfium.ps1
   ```
3. Verify the test suite passes:
   ```powershell
   cargo test --workspace
   ```

## Workspace Layout

- `crates/pede-ef-plugin-api`: Extension traits, full JSON theme schema (`ThemeSpec`, `ThemeOpacity`, `ThemeBackgrounds`), folder + single-file `.json` mod discovery (`mods/`), shortcut hooks & pipelines, dockable panel IDs, and command registry.
- `crates/pede-ef-core`: Zero-copy `memmap2` PDF loading, lazy structural indexing, `.pedeef` safe workspaces + WAL journal, Undo/Redo snapshots, outline/merged-cell & layout tables (`.xlsx`/CSV/HTML), formulas, 14-format `rxing` QR/barcodes, `ttf-parser` glyph SVG, page/merge/image/svg/font/text/link/signature/metadata manipulation, and incremental/repack exporters.
- `crates/pede-ef-render`: Hybrid renderer dynamically binding `pdfium.dll` with pure-Rust wireframe fallback, 11 vector shapes, 3-mode OCR arrangement + scan-appearance mimicry + TrueType glyph synthesis (`glyph_font`) + `glyph_atlas`, LRU tile/thumbnail cache, and background render worker.
- `crates/pede-ef-mcp`: Official `rmcp` MCP server (`--mcp` stdio) with 49 token-optimized PDF tools (`pdf_guide`, `pdf_batch`, `pdf_find`, `pdf_replace`, shapes, SVG, OCR, QR scan, measure).
- `crates/pede-ef-ui`: Immediate-mode GPU GUI (`eframe`/`egui 0.38` + `egui_dock`), multi-tab & multi-view canvas, cross-page marquee/lasso selection, 4-edge rulers + 1:1 physical DPI calibration, unified panel chrome, `View / Panels` 1-click placement & hover previews, Tables/Formulas/Codes/Shortcuts/Font Viewer panels, N-Up/duplex print engine, Figma-style handles & property inspector.
- `crates/pede-ef-app`: CLI + GUI/MCP entrypoint binary.

## Knowledge Graph & Documentation (Token-Efficient Workflow)

- **[graphify-out/wiki/index.md](graphify-out/wiki/index.md)** & **[graphify-out/GRAPH_REPORT.md](graphify-out/GRAPH_REPORT.md)**: Persistent workspace knowledge graph (`1816+` AST + concept nodes) — run `graphify query "<topic>"` or open `graphify-out/graph.html` instead of scanning large files manually. Run `graphify update .` after code changes.
- **[AGENTS.md](AGENTS.md)**: Authoritative developer & AI coding-agent reference (crate/file map, fast per-crate test commands, critical UI/PDFium invariants).
- **[CLAUDE.md](CLAUDE.md)**, **[.github/copilot-instructions.md](.github/copilot-instructions.md)**, & **[.cursor/rules/pede-ef.mdc](.cursor/rules/pede-ef.mdc)**: Tool-specific context entrypoints pointing to `AGENTS.md`, `graphify-out/`, and the build/test loop.
- **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**: Crate dependency graph, dual-engine dataflow, coordinate/1:1 calibration math, and step-by-step extension recipes.
- **[docs/MCP_AGENT_GUIDE.md](docs/MCP_AGENT_GUIDE.md)**: Token-optimized MCP client playbook and 49-tool catalog.

## Extending pede-ef

### Custom JSON Themes
Create `themes/<name>.json` following `themes/dark.json` or `themes/light.json` (or configure opacity sliders and background images inside **Preferences**). Editing the active JSON theme file hot-reloads in real time while the app is open.

### Drop-In Mods (`mods/<id>/mod.json` or `mods/*.json`)
Drop a folder inside `mods/` containing a `mod.json` (or a standalone `mods/<name>.json`) matching `ModManifest` in `crates/pede-ef-plugin-api/src/mod_manifest.rs` to bundle custom JSON themes, background images, shortcut hooks, multi-step pipelines, and toolbar commands. See [mods/README.md](mods/README.md) for details.

## Pull Request Checklist

- Keep changes focused, avoid unnecessary dependencies, and preserve portability (no mandatory registry or installer hooks).
- Run `cargo test --workspace --locked` with zero warnings and verify release builds (`cargo build --release --locked -p pede-ef-app`).
- Run `graphify update .` (and re-export HTML/wiki if needed) when adding or refactoring modules.
- Update `README.md` or `CHANGELOG.md` if adding user-facing features, CLI flags, or MCP tools.

## License & Contributions

**pede-ef** is licensed under the [**PolyForm Noncommercial License 1.0.0**](LICENSE) (see [NOTICE](NOTICE)). Anyone is welcome to read the source, open issues, and contribute improvements for non-commercial use; commercial use requires a separate written agreement with the copyright holder. By submitting a pull request, you agree to license your contributions under the PolyForm Noncommercial License 1.0.0.
