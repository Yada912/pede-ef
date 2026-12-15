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

- `crates/pede-ef-plugin-api`: Extension traits, JSON theme schema (`ThemeSpec`), mod discovery (`mods/<id>/mod.json`), dockable panel IDs, and command registry.
- `crates/pede-ef-core`: Zero-copy `memmap2` PDF loading, lazy structural indexing, `.pedeef` safe workspaces + WAL journal, Undo/Redo snapshots, page ops, merge, image/SVG/QR-barcode/font/text/link/signature/metadata manipulation, and incremental/repack exporters.
- `crates/pede-ef-render`: Hybrid renderer dynamically binding `pdfium.dll` with pure-Rust wireframe fallback, 11 vector shapes, OCR arrangement + scan-appearance mimicry + TrueType glyph synthesis (`glyph_font`), LRU tile/thumbnail cache, and background render worker.
- `crates/pede-ef-mcp`: Official `rmcp` MCP server (`--mcp` stdio) with 49 token-optimized PDF tools (`pdf_guide`, `pdf_batch`, `pdf_find`, `pdf_replace`, shapes, SVG, OCR, QR scan, measure).
- `crates/pede-ef-ui`: Immediate-mode GPU GUI (`eframe`/`egui` + `egui_dock`), multi-tab & multi-view canvas, 4-edge rulers + 1:1 physical DPI calibration, Find & Replace, N-Up/duplex print engine, Figma-style handles & property inspector.
- `crates/pede-ef-app`: CLI + GUI/MCP entrypoint binary.

## Documentation & Token-Efficient Development Pipeline

- **[AGENTS.md](AGENTS.md)**: Authoritative developer & AI coding-agent reference (crate/file map, fast per-crate test commands, critical UI/PDFium invariants).
- **[CLAUDE.md](CLAUDE.md)**, **[.github/copilot-instructions.md](.github/copilot-instructions.md)**, & **[.cursor/rules/pede-ef.mdc](.cursor/rules/pede-ef.mdc)**: Tool-specific context entrypoints pointing to `AGENTS.md` and the build/test loop.
- **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**: Crate dependency graph, dual-engine dataflow, coordinate/1:1 calibration math, and step-by-step extension recipes.
- **[docs/MCP_AGENT_GUIDE.md](docs/MCP_AGENT_GUIDE.md)**: Token-optimized MCP client playbook and 49-tool catalog.

## Extending pede-ef

### Custom JSON Themes
Create `themes/<name>.json` following `themes/dark.json` or `themes/light.json`. Editing the active JSON theme file hot-reloads in real time while the app is open.

### Mods (`mods/<id>/mod.json`)
Place a folder inside `mods/` containing a `mod.json` matching `ModManifest` in `crates/pede-ef-plugin-api/src/mod_manifest.rs` to bundle custom JSON themes, toolbar commands, and metadata. See [mods/README.md](mods/README.md) for details.

## Pull Request Checklist

- Keep changes focused, avoid unnecessary dependencies, and preserve portability (no mandatory registry or installer hooks).
- Run `cargo test --workspace` with zero warnings and verify release builds (`cargo build --release -p pede-ef-app`).
- Update `README.md` or `CHANGELOG.md` if adding user-facing features, CLI flags, or MCP tools.
