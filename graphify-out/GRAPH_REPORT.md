# Graph Report - pede-ef  (2026-12-18)

## Corpus Check
- 95 files · ~156,387 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 7 file(s) not represented in the graph (top: (none) 3, .toml 1, .mdc 1)

## Summary
- 1888 nodes · 5575 edges · 72 communities (62 shown, 10 thin omitted)
- Extraction: 91% EXTRACTED · 9% INFERRED · 0% AMBIGUOUS · INFERRED: 486 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `aae21b1c`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- String
- ocr.rs
- pede-ef-render/src/lib.rs
- fs_props.rs
- canvas.rs
- PanelId
- PdfDocumentHandle
- ops/tables.rs
- pede-ef-plugin-api/src/theme.rs
- ThemeManager
- panels/pages.rs
- fonts.rs
- svg.rs
- RenderWorker
- atomic_write
- ops/codes.rs
- save_document_to_bytes
- ops/formulas.rs
- ShortcutRegistry
- state.rs
- app.rs
- images.rs
- page_id_at
- print.rs
- .new
- execute_print_job
- AppState
- icons.rs
- links.rs
- egui
- text.rs
- find_replace.rs
- guide_about.rs
- show_formulas_panel
- serde
- show_print_modal
- Option
- draw_drop_overlay
- widgets.rs
- sign.rs
- PrintDialogState
- engine_tests.rs
- .refresh_page_inspection
- PrintSettings
- RulerUnit
- metadata.rs
- fallback.rs
- show_inspector
- pede-ef-ui/src/lib.rs
- pede-ef-app
- vectors.rs
- show_active_canvas_pane
- fs
- README.md
- export.rs
- Changelog
- Contributing to pede-ef
- VisualPageObject
- main.rs
- pede-ef Portable PDF Editor & Automation Suite
- Key Capabilities
- CLAUDE.md — Claude Code Guide for pede-ef
- bug_report.md
- Security Policy
- decode_pdf_string
- feature_request.md
- Building from Source & Creating Releases
- PULL_REQUEST_TEMPLATE.md
- How to Use It

## God Nodes (most connected - your core abstractions)
1. `AppState` - 262 edges
2. `PedeEfMcpServer` - 65 edges
3. `ok_json()` - 53 edges
4. `to_color32()` - 40 edges
5. `execute_print_job()` - 36 edges
6. `PanelId` - 35 edges
7. `PdfDocumentHandle` - 34 edges
8. `show_active_canvas_pane()` - 31 edges
9. `RenderError` - 28 edges
10. `HybridRenderer` - 28 edges

## Surprising Connections (you probably didn't know these)
- `mod_manifest_discovery_works()` --calls--> `discover_mods()`  [INFERRED]
  crates/pede-ef-plugin-api/tests/plugin_api_tests.rs → crates/pede-ef-plugin-api/src/mod_manifest.rs
- `embedded_themes_roundtrip()` --calls--> `parse_hex_color()`  [INFERRED]
  crates/pede-ef-plugin-api/tests/plugin_api_tests.rs → crates/pede-ef-plugin-api/src/theme.rs
- `rotate_pages()` --calls--> `read_inherited_int()`  [INFERRED]
  crates/pede-ef-core/src/ops/pages.rs → crates/pede-ef-core/src/mmap_doc.rs
- `set_orientation()` --calls--> `read_inherited_int()`  [INFERRED]
  crates/pede-ef-core/src/ops/pages.rs → crates/pede-ef-core/src/mmap_doc.rs
- `scan_image_placements()` --calls--> `obj_to_f64()`  [INFERRED]
  crates/pede-ef-core/src/ops/images.rs → crates/pede-ef-core/src/mmap_doc.rs

## Import Cycles
- 2-file cycle: `crates/pede-ef-ui/src/print.rs -> crates/pede-ef-ui/src/state.rs -> crates/pede-ef-ui/src/print.rs`

## Communities (72 total, 10 thin omitted)

### Community 0 - "String"
Cohesion: 0.07
Nodes (54): AddImageReq, AddLinkReq, AddShapeReq, AddSignatureReq, AddSvgReq, AddTextBoxReq, AddWatermarkReq, BatchOp (+46 more)

### Community 1 - "ocr.rs"
Cohesion: 0.05
Nodes (56): CachedFrame, CacheStats, RenderCache, TileCacheKey, approx_char_weight(), build_glyph_atlas_from_ocr(), clone_background_patch_for_rect(), color_dist() (+48 more)

### Community 2 - "pede-ef-render/src/lib.rs"
Cohesion: 0.07
Nodes (26): AlignEdge, candidate_pdfium_paths(), compute_layer_permutation(), ExtractedVisualImage, fnv1a_sample_hash(), HybridRenderer, ImageExtractMode, LayerOrderOp (+18 more)

### Community 3 - "fs_props.rs"
Cohesion: 0.10
Nodes (28): CloseHandle(), CreateFileW(), FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_ALL (+20 more)

### Community 4 - "canvas.rs"
Cohesion: 0.19
Nodes (18): commit_inline_text_edit(), draw_box_ocr_overlay(), draw_four_edge_rulers(), draw_measurements(), fit_rect_aspect(), format_ruler_tick(), paint_layout_sibling_pages(), pick_ruler_major_step() (+10 more)

### Community 5 - "PanelId"
Cohesion: 0.07
Nodes (13): PanelId, default_dock_target_for(), default_popout_size(), DockViewer, DockViewer<'a>, LayoutAction, open_panel_with_target_supports_popout_and_edge_docking(), PanelOpenTarget (+5 more)

### Community 6 - "PdfDocumentHandle"
Cohesion: 0.13
Nodes (12): DocumentSummary, find_subslice(), obj_to_f64(), ObjectLocation, PageSummary, parse_classic_xref_offsets(), PdfDocumentHandle, read_inherited_box() (+4 more)

### Community 7 - "ops/tables.rs"
Cohesion: 0.09
Nodes (51): assign_frags_row_cells(), borderless_layout_handles_alignment_wrapped_lines_and_colspan(), build_table_from_rows(), build_worksheet_xml(), CellFrag, cluster_coords_asc(), cluster_spans_into_rows(), col_letters() (+43 more)

### Community 8 - "pede-ef-plugin-api/src/theme.rs"
Cohesion: 0.06
Nodes (21): BackgroundFit, parse_hex_color(), Rgba8, ThemeBackgrounds, ThemeColors, ThemeError, ThemeMetrics, ThemeMode (+13 more)

### Community 9 - "ThemeManager"
Cohesion: 0.06
Nodes (21): discover_mods(), load_mod_from_manifest(), LoadedMod, ModActionPipeline, ModManifest, ModPanelHook, ModShortcutHook, ModToolHook (+13 more)

### Community 10 - "panels/pages.rs"
Cohesion: 0.09
Nodes (28): collect_references(), merge_pdfs(), MergeInput, MergeSourceSpec, delete_pages(), extract_pages(), find_pages_root_id(), Orientation (+20 more)

### Community 11 - "fonts.rs"
Cohesion: 0.09
Nodes (38): analyze_font_charset_and_format(), build_handoff_html(), build_specimen_string(), build_specimen_svg(), collect_page_font_samples(), detect_sfnt_extension(), draw_bitmap_text(), evaluate_keyboard_languages() (+30 more)

### Community 12 - "svg.rs"
Cohesion: 0.11
Nodes (35): add_svg_to_page(), apply_decl(), arc_segments_end_at_target(), arc_to_beziers(), collect_gradients(), ellipse_segs(), emit_segs(), extract_css_rules() (+27 more)

### Community 13 - "RenderWorker"
Cohesion: 0.07
Nodes (9): CommandAction, CommandContext, CommandRegistry, ToolDescriptor, PingAction, RenderJob, RenderOutput, RenderPriority (+1 more)

### Community 14 - "atomic_write"
Cohesion: 0.08
Nodes (8): CoreError, atomic_write(), ProjectManifest, ProjectOpRecord, SafeProject, sha256_file_streaming(), EditHistory, HistoryEntry

### Community 15 - "ops/codes.rs"
Cohesion: 0.10
Nodes (26): barcode_scanning_decodes_code39_and_classifies_content(), build_email_payload(), build_geo_payload(), build_sms_payload(), build_vcard_payload(), build_wifi_payload(), classify_code_text(), code39_pattern() (+18 more)

### Community 16 - "save_document_to_bytes"
Cohesion: 0.15
Nodes (12): save_document_to_bytes(), build_pdf_file(), mcp_router_lists_all_tools_and_runs_end_to_end(), inspect_visual_objects_original_font_edit_and_figma_transforms(), layer_reordering_all_image_exports_and_ocr_arrangement(), make_sample_pdf(), make_text_and_path_pdf(), moving_clipped_object_does_not_crop_pixels() (+4 more)

### Community 17 - "ops/formulas.rs"
Cohesion: 0.17
Nodes (24): expr_to_mathml_inner(), extract_formulas_from_spans(), ExtractedFormula, format_formula(), FormulaFormat, FormulaSpan, latex_to_asciimath(), latex_to_mathml() (+16 more)

### Community 18 - "ShortcutRegistry"
Cohesion: 0.13
Nodes (9): capture_pressed_chord(), def_entry(), egui_key_to_name(), KeyChord, normalize_key_name(), shortcut_registry_custom_conflict_and_roundtrip(), ShortcutEntry, ShortcutRegistry (+1 more)

### Community 19 - "state.rs"
Cohesion: 0.10
Nodes (22): WatermarkAnchor, ClipboardItem, ClipboardItemKind, default_panel_open_targets(), DisplayPrefs, DocumentTabSnapshot, FindMatch, FindMatchMode (+14 more)

### Community 20 - "app.rs"
Cohesion: 0.12
Nodes (4): PedeEfApp, show_add_link_modal(), show_calibrate_modal(), show_code_scan_modal()

### Community 21 - "images.rs"
Cohesion: 0.19
Nodes (23): add_image_to_page(), apply_mat(), collect_images_from_res_dict(), collect_page_image_xobjects(), decode_stream_to_rgba(), describe_color_space(), describe_filter(), embed_image_xobject() (+15 more)

### Community 22 - "page_id_at"
Cohesion: 0.37
Nodes (12): append_page_operations(), collect_page_resource_dicts(), ensure_page_resources_dict(), ensure_resource_subdict(), ensure_standard_font(), page_dimensions_pt(), page_id_at(), page_ids() (+4 more)

### Community 23 - "print.rs"
Cohesion: 0.08
Nodes (28): BitmapInfoHeader, CellPlacementMm, DM_COLLATE, DM_COLOR, DM_COPIES, DM_DUPLEX, DM_IN_BUFFER, DM_ORIENTATION (+20 more)

### Community 25 - "execute_print_job"
Cohesion: 0.15
Nodes (20): ClosePrinter(), CreateDCW(), CreatePen(), DeleteDC(), DeleteObject(), DocumentPropertiesW(), EndDoc(), EndPage() (+12 more)

### Community 26 - "AppState"
Cohesion: 0.10
Nodes (7): ActiveTool, align_selected_measurement_snaps_endpoints_to_object(), AppState, DocumentViewPane, open_find_panel_defaults_floating_until_user_docks(), PageLayoutMode, SelectSimilarMode

### Community 27 - "icons.rs"
Cohesion: 0.14
Nodes (22): ShapeKind, danger_icon_button(), draw_icon(), icon_button(), IconKind, small_icon_button(), tool_button(), pack_toolbar_rows() (+14 more)

### Community 28 - "links.rs"
Cohesion: 0.29
Nodes (10): add_link(), apply_target_to_dict(), LinkTarget, list_page_links(), parse_dest(), parse_link_target(), PdfLinkInfo, remove_link() (+2 more)

### Community 31 - "text.rs"
Cohesion: 0.18
Nodes (9): add_text_box(), edit_text_run(), is_font_cid_or_subset(), list_page_text_runs(), mul_mat(), TextAlign, TextBoxSpec, TextRunInfo (+1 more)

### Community 32 - "find_replace.rs"
Cohesion: 0.22
Nodes (13): apply_replace_image(), apply_replace_text(), apply_replace_vector_color(), color_close(), delete_all_matches(), is_bg_rect(), jump_to_match(), matches_object() (+5 more)

### Community 33 - "guide_about.rs"
Cohesion: 0.13
Nodes (18): apply_layer_order_action(), apply_object_transform(), align_or_object(), execute_command_id(), execute_search_command(), execute_search_command_headless(), filter_search_commands(), GUIDE_SECTIONS (+10 more)

### Community 34 - "show_formulas_panel"
Cohesion: 0.21
Nodes (9): show_codes_panel(), show_scan_decode_tab(), show_formulas_panel(), show_measurements_panel(), show_shortcuts_panel(), panel_empty_state(), panel_section_card(), panel_sub_header() (+1 more)

### Community 35 - "serde"
Cohesion: 0.15
Nodes (7): apply_watermark(), compute_watermark_positions(), ensure_ext_gstate(), WatermarkSource, WatermarkSpec, WatermarkTiling, show_watermark_modal()

### Community 36 - "show_print_modal"
Cohesion: 0.17
Nodes (12): build_print_instructions(), build_print_sheets(), DuplexMode, expand_copies(), filter_sheets_for_pass(), from_wide_ptr(), parse_custom_print_pages(), PrintPass (+4 more)

### Community 37 - "Option"
Cohesion: 0.13
Nodes (7): OcrMode, AtlasTextField, CodesPanelState, CopiedTextStyle, detect_monitor_physical_ppi(), GeneratedVectorFont, OcrAsyncResult

### Community 38 - "draw_drop_overlay"
Cohesion: 0.29
Nodes (3): show_clipboard_panel(), show_history_panel(), draw_drop_overlay()

### Community 39 - "widgets.rs"
Cohesion: 0.26
Nodes (10): eval_math_expr(), figma_number_field(), format_num(), format_plain(), parse_expr(), parse_factor(), parse_term(), PickedFontChoice (+2 more)

### Community 40 - "sign.rs"
Cohesion: 0.22
Nodes (11): add_signature(), CatalogSignaturePerms, DigitalSignatureInfo, list_digital_signatures(), prepare_acroform_signature_field(), read_catalog_signature_perms(), remove_digital_signature(), SignatureAppearance (+3 more)

### Community 41 - "PrintDialogState"
Cohesion: 0.16
Nodes (7): enumerate_printers(), EnumPrintersW(), GetDefaultPrinterW(), nup_grouping_gaps_and_duplex_mirroring(), print_page_resolution_and_copies(), PrintDialogState, PrinterDeviceInfo

### Community 42 - "engine_tests.rs"
Cohesion: 0.22
Nodes (11): detect_pdf_eof_revisions(), extract_pdf_revision_bytes(), PdfRevisionVersion, build_rich_fixture_pdf(), images_vectors_fonts_text_links_sign_metadata_and_safe_project(), large_500_page_mmap_and_incremental_export(), make_jpeg_bytes(), make_png_bytes() (+3 more)

### Community 44 - "PrintSettings"
Cohesion: 0.20
Nodes (9): BackSideRotation, compute_sheet_layout(), NUpOrder, PrintOrientation, PrintPaper, PrintRangeMode, PrintScaleMode, PrintSettings (+1 more)

### Community 45 - "RulerUnit"
Cohesion: 0.20
Nodes (4): PaperUnit, .ALL, RulerUnit, .ALL

### Community 46 - "metadata.rs"
Cohesion: 0.21
Nodes (14): build_xmp_packet(), escape_xml(), format_pdf_date_human(), human_to_pdf_date(), local_now_human(), pdf_date_now(), PdfCatalogAttributes, PdfMetadata (+6 more)

### Community 47 - "fallback.rs"
Cohesion: 0.27
Nodes (3): draw_rect_outline(), put_px(), render_wireframe_page()

### Community 48 - "show_inspector"
Cohesion: 0.15
Nodes (14): open_add_link_for_selection(), apply_style_to_selection(), copy_image_to_clipboard(), copy_text_formatting(), copy_text_to_clipboard(), copy_visual_image_to_clipboard(), extract_selected_visual_image_dialog(), handle_canvas_shortcuts() (+6 more)

### Community 50 - "pede-ef-app"
Cohesion: 0.73
Nodes (6): pede-ef-app, pede-ef-core, pede-ef-mcp, pede-ef-plugin-api, pede-ef-render, pede-ef-ui

### Community 51 - "vectors.rs"
Cohesion: 0.18
Nodes (10): apply_mat(), compute_bbox(), export_page_vector_by_index_to_svg(), export_vector_to_svg(), GraphicsState, list_page_vectors(), mul_mat(), PathSegment (+2 more)

### Community 54 - "show_active_canvas_pane"
Cohesion: 0.21
Nodes (16): commit_measure_segment(), compute_drag_rotation_deg(), compute_resized_bounds(), handle_measure_click(), handle_page_click(), hit_test_transform_handle(), object_hits_lasso(), page_pdf_to_screen() (+8 more)

### Community 55 - "fs"
Cohesion: 0.18
Nodes (4): find_msvc_rc_candidates(), main(), embedded_themes_roundtrip(), mod_manifest_discovery_works()

### Community 56 - "README.md"
Cohesion: 0.15
Nodes (12): All 49 MCP Tools, Contributing & License, Customization: Themes, Mods & Shortcuts, Download & Release Editions, How It Works (Architecture), Knowledge Graph & AI Contributor Guide, License (Non-Commercial Source-Available), MCP Server Integration (AI Agents) (+4 more)

### Community 57 - "export.rs"
Cohesion: 0.35
Nodes (5): build_incremental_delta(), export_document(), ExportMode, ExportStats, paths_equal()

### Community 58 - "Changelog"
Cohesion: 0.20
Nodes (9): Changelog, Highlights, Highlights, Highlights, Highlights, [v0.1.0] - 2026-12-07, [v0.2.0] - 2026-12-09, [v0.3.0] - 2026-12-15 (+1 more)

### Community 59 - "Contributing to pede-ef"
Cohesion: 0.22
Nodes (9): Contributing to pede-ef, Custom JSON Themes, Drop-In Mods (`mods/<id>/mod.json` or `mods/*.json`), Extending pede-ef, Knowledge Graph & Documentation (Token-Efficient Workflow), License & Contributions, Prerequisites (Windows), Pull Request Checklist (+1 more)

### Community 60 - "VisualPageObject"
Cohesion: 0.43
Nodes (7): VisualObjectKind, VisualPageObject, find_closest_image_index(), find_closest_vector_index(), hit_test_visual_object(), is_page_background_obj(), select_visual_object()

### Community 62 - "pede-ef Portable PDF Editor & Automation Suite"
Cohesion: 0.33
Nodes (4): Architectural Rules, Build & Verification (Windows MSVC & GNU), GitHub Copilot Instructions — pede-ef, pede-ef Portable PDF Editor & Automation Suite

### Community 63 - "Key Capabilities"
Cohesion: 0.33
Nodes (6): Deep PDF Manipulation & Extraction, Flexible & Safe Saving, Key Capabilities, Multi-Document Workspace & Combining, N-Up, 2-Sided & Fixed-Margin Cut Printing (`Ctrl+P`), Visual Canvas, Multi-View & Direct Editing

### Community 64 - "CLAUDE.md — Claude Code Guide for pede-ef"
Cohesion: 0.40
Nodes (4): CLAUDE.md — Claude Code Guide for pede-ef, Critical Invariants, Fast Verification Loop, Workspace Snapshot

### Community 65 - "bug_report.md"
Cohesion: 0.40
Nodes (4): Logs or Screenshots, Release Edition & Version, Steps to Reproduce, Summary

### Community 66 - "Security Policy"
Cohesion: 0.40
Nodes (4): Reporting a Vulnerability, Scope & Architecture Notes, Security Policy, Supported Versions

### Community 68 - "feature_request.md"
Cohesion: 0.50
Nodes (3): Lightweight & Portability Fit, Problem or Workflow, Proposed Solution

### Community 69 - "Building from Source & Creating Releases"
Cohesion: 0.50
Nodes (4): 1. Prerequisites, 2. Fetch PDFium, Test & Build, 3. Generate Portable Release Archives, Building from Source & Creating Releases

### Community 71 - "How to Use It"
Cohesion: 0.67
Nodes (3): CLI Options, How to Use It, Keyboard Shortcuts

## Knowledge Gaps
- **88 isolated node(s):** `GENERIC_WRITE_ATTRS`, `FILE_SHARE_ALL`, `OPEN_EXISTING`, `FILE_FLAG_BACKUP_SEMANTICS`, `INVALID_HANDLE` (+83 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 347 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **10 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `AppState` connect `AppState` to `ocr.rs`, `pede-ef-render/src/lib.rs`, `fs_props.rs`, `canvas.rs`, `PanelId`, `PdfDocumentHandle`, `ops/tables.rs`, `ThemeManager`, `panels/pages.rs`, `fonts.rs`, `RenderWorker`, `atomic_write`, `ops/codes.rs`, `ops/formulas.rs`, `ShortcutRegistry`, `state.rs`, `app.rs`, `images.rs`, `print.rs`, `.new`, `icons.rs`, `links.rs`, `egui`, `.log`, `text.rs`, `find_replace.rs`, `guide_about.rs`, `show_formulas_panel`, `serde`, `show_print_modal`, `Option`, `draw_drop_overlay`, `widgets.rs`, `sign.rs`, `PrintDialogState`, `engine_tests.rs`, `.refresh_page_inspection`, `RulerUnit`, `metadata.rs`, `show_inspector`, `vectors.rs`, `show_active_canvas_pane`, `export.rs`, `VisualPageObject`?**
  _High betweenness centrality (0.380) - this node is a cross-community bridge._
- **Why does `pede-ef Portable PDF Editor & Automation Suite` connect `pede-ef Portable PDF Editor & Automation Suite` to `fonts.rs`, `ops/codes.rs`, `ops/formulas.rs`, `README.md`, `main.rs`?**
  _High betweenness centrality (0.083) - this node is a cross-community bridge._
- **Why does `PdfDocumentHandle` connect `PdfDocumentHandle` to `String`, `state.rs`, `.new`, `export.rs`, `AppState`?**
  _High betweenness centrality (0.035) - this node is a cross-community bridge._
- **What connects `GENERIC_WRITE_ATTRS`, `FILE_SHARE_ALL`, `OPEN_EXISTING` to the rest of the system?**
  _88 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `String` be split into smaller, more focused modules?**
  _Cohesion score 0.07131782945736434 - nodes in this community are weakly interconnected._
- **Should `ocr.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.05025699600228441 - nodes in this community are weakly interconnected._
- **Should `pede-ef-render/src/lib.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.0688088283024992 - nodes in this community are weakly interconnected._