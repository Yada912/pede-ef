# GitHub Copilot Instructions — pede-ef

Start with [AGENTS.md](../AGENTS.md) and [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md) for the full 6-crate map (`plugin-api`, `core`, `render`, `mcp`, `ui`, `app`), extension checklists, and runtime invariants. Prefer querying the knowledge graph (`graphify-out/wiki/index.md` or `graphify query "<question>"`) over broad file scans, and run `graphify update .` after code edits.

## Build & Verification (Windows MSVC & GNU)
- Run fast per-crate checks while iterating: `cargo test -p <crate>` (e.g. `pede-ef-core`, `pede-ef-render`, `pede-ef-mcp`, `pede-ef-ui --lib`).
- Always verify `cargo test --workspace --locked` passes with **zero warnings** before committing, and update `Cargo.lock` if `Cargo.toml` changes.
- Verify release builds with `cargo build --release --locked -p pede-ef-app`.

## Architectural Rules
- **Portability**: Resolve `themes/`, `mods/`, `pdfium.dll`, `workspace_layout.json`, and `display_prefs.json` via `portable_root()`; never write to `%APPDATA%` or the Windows Registry.
- **UI & Icons**: Use `IconKind` custom vector painting in `crates/pede-ef-ui/src/icons.rs` rather than Unicode symbol glyphs/emojis, and use `egui 0.38` `ColorImage::resolution()` / `TextureHandle::resolution_vec2()`.
- **PDFium Safety**: Read `t_obj.text()` while objects are attached to a `PdfPage`, and keep clip paths (`transform_clip_paths_raw`) and `SavedObjPaint` colors preserved on transforms/reorders.
- **MCP Sync**: Keep `crates/pede-ef-mcp/src/lib.rs`, `docs/MCP_AGENT_GUIDE.md`, and `crates/pede-ef-ui/src/panels/mcp_guide.rs` synchronized when adding or changing MCP tools.
