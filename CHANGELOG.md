# Changelog

All notable changes to **pede-ef** are documented here.

## [v0.1.0] - 2026-12-07

### Highlights
- **Portable Windows Release Packaging**: Multi-edition portable ZIP bundles (`Portable Full`, `Standalone Lite`, `MCP Agent Pack`) + `SHA256SUMS.txt`, automatic sibling asset discovery (`portable_root()`), zero installer, zero Registry writes.
- **Gigabyte-Scale Core (`pede-ef-core`)**: Zero-copy `memmap2` opening, lazy page/structure indexing, `.pedeef` safe project workspaces with WAL recovery, atomic saves, Undo/Redo, and `OriginalContextIncremental` vs. `CleanRepack` export.
- **Comprehensive Editor & IDE Workspace (`pede-ef-ui`)**:
  - Multi-tab document bar with live edits synced into **Combine PDFs & Images** and drag-to-reorder tabs.
  - Box select, Lasso select, Select Similar (`SameImage`, `SameTextContent`, `SameTextFormatting`, `SameColor`), `Shift` multi-select, instant `Esc` & empty-click deselect, and background-fill filtering.
  - Figma-style 8-point resize + outer-corner rotate handles, scrubber math fields, alignment shortcuts (`Alt+W/A/S/D/H/V`), flip (`Shift+H/V`), vector fill/stroke styling, and inline text editing preserving embedded fonts.
  - Drag-and-drop **Pages** organizer, **Clipboard** & **History** panels, 4-side dockable panels with pop-out native OS windows, customizable JSON themes (`dark.json`, `light.json`), system/custom UI fonts, and `Ctrl+Wheel` zoom.
  - Lossless image extraction/placement/images-to-pages, vector-to-SVG copy/export, embedded link CRUD, freehand/typed signatures, Info + XMP metadata editor, and Font Searcher Handoff Pack generation (`.ttf`/`.otf` + specimen sheets + HTML/JSON).
  - N-Up printing (`1/2/4/6/9/16-Up` or custom `cols × rows`, H/V gaps), Auto & Manual 2-Sided printing (custom back rotation, back column mirroring, X/Y offset calibration, clear step-by-step Print Guide, red fixed-margin cut preview).
  - Choice between **Save Changes to Current File (In-Place)** and **Save as Duplicate Copy & Switch Active File**.
- **Built-in MCP Server (`pede-ef-mcp`)**: 32 stdio JSON-RPC tools (`--mcp`) for AI coding agents and automation pipelines.
