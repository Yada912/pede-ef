# CLAUDE.md — Claude Code Guide for pede-ef

Read **[AGENTS.md](AGENTS.md)** first (then [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/MCP_AGENT_GUIDE.md](docs/MCP_AGENT_GUIDE.md)) before scanning files — it holds the crate/file map, coordinate math, and hard-won pitfalls so you spend fewer tokens.

## Workspace Snapshot
- `pede-ef-plugin-api`: `ThemeSpec`, `ModManifest`, `PanelId`, `CommandRegistry`
- `pede-ef-core`: Zero-copy `memmap2` PDFs, `lopdf` ops, `.pedeef` WAL workspaces, SVG import, `rxing` barcode/QR
- `pede-ef-render`: Hybrid `pdfium.dll` + wireframe renderer, 3-mode OCR, `glyph_font` (`.ttf`), `glyph_atlas`, LRU tile cache
- `pede-ef-mcp`: `rmcp` stdio MCP server (`49` tools; keep `#[tool_handler(version = "...")]` literal in sync with `Cargo.toml`)
- `pede-ef-ui`: `eframe`/`egui 0.38` + `egui_dock` desktop workspace, canvas, rulers, N-Up/duplex print, `guide_about` (`Ctrl+K`)
- `pede-ef-app`: CLI (`--version`, `--mcp`, `--theme`) + GUI launcher

## Fast Verification Loop
- Iterate with per-crate tests: `cargo test -p pede-ef-core`, `cargo test -p pede-ef-render`, `cargo test -p pede-ef-mcp`, `cargo test -p pede-ef-ui --lib`
- Before finishing, run `cargo test --workspace --locked` (0 warnings required; refresh `Cargo.lock` whenever deps or version change).

## Critical Invariants
- Keep strict portability (`portable_root()` beside `pede-ef.exe`; never write `%APPDATA%` or Registry).
- Use `IconKind` vector icons in `crates/pede-ef-ui/src/icons.rs` — never Unicode emojis or symbols on buttons.
- Use `ColorImage::resolution()` / `TextureHandle::resolution_vec2()` on `egui 0.38`.
- Preserve clip paths (`transform_clip_paths_raw`) and `SavedObjPaint` state across PDFium object transforms/detaches (`t_obj.text()` before `remove_object_at_index(0)`).
- Stay MSVC + GNU dual-toolchain compatible (`--locked` CI runs on `windows-latest` MSVC).
