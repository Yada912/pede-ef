# Graph Report - pede-ef  (2026-12-31)

## Corpus Check
- 99 files · ~178,829 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 7 file(s) not represented in the graph (top: (none) 3, .toml 1, .mdc 1)

## Summary
- 2315 nodes · 6291 edges · 234 communities (74 shown, 160 thin omitted)
- Extraction: 92% EXTRACTED · 8% INFERRED · 0% AMBIGUOUS · INFERRED: 523 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `8a073ef5`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- String
- ocr.rs
- pede-ef-render/src/lib.rs
- fs_props.rs
- scan.rs
- PanelId
- PdfDocumentHandle
- ops/tables.rs
- pede-ef-plugin-api/src/theme.rs
- ThemeManager
- panels/pages.rs
- fonts.rs
- svg.rs
- RenderWorker
- scanner.rs
- render_tests.rs
- ops/formulas.rs
- ShortcutRegistry
- state.rs
- app.rs
- images.rs
- text.rs
- print.rs
- AppState
- execute_print_job
- ScanQuad
- toolbar.rs
- links.rs
- RgbaImage
- ScanProcessOptions
- find_replace.rs
- small_icon_button
- egui
- page_id_at
- show_print_modal
- Option
- draw_dotted_segment
- widgets.rs
- engine_tests.rs
- PrintDialogState
- RulerUnit
- fonts_links_sign_meta.rs
- .new
- pede-ef-app
- main.rs
- canvas.rs
- fs
- README.md
- Changelog
- Contributing to pede-ef
- pede-ef Portable PDF Editor & Automation Suite
- Key Capabilities
- CLAUDE.md — Claude Code Guide for pede-ef
- bug_report.md
- Security Policy
- feature_request.md
- Building from Source & Creating Releases
- PULL_REQUEST_TEMPLATE.md
- How to Use It
- steps
- presentation.rs
- apply_watermark
- glyph_font.rs
- CommandRegistry
- .log
- steps
- RenderCache
- CachedFrame
- webcam.rs
- mod_manifest.rs
- serde
- PaperSize
- ScannerPanelState
- error.rs
- ops/codes.rs
- Option
- PrintSettings
- branding.rs
- console_settings.rs
- show_mcp_guide_panel
- panel_section_card

## God Nodes (most connected - your core abstractions)
1. `AppState` - 296 edges
2. `PedeEfMcpServer` - 65 edges
3. `ok_json()` - 53 edges
4. `to_color32()` - 43 edges
5. `execute_print_job()` - 36 edges
6. `PanelId` - 35 edges
7. `PdfDocumentHandle` - 34 edges
8. `show_active_canvas_pane()` - 31 edges
9. `RenderError` - 28 edges
10. `HybridRenderer` - 28 edges

## Surprising Connections (you probably didn't know these)
- `moving_clipped_object_does_not_crop_pixels()` --calls--> `save_document_to_bytes()`  [INFERRED]
  crates/pede-ef-render/tests/render_tests.rs → crates/pede-ef-core/src/ops/export.rs
- `reordering_layers_preserves_object_colors()` --calls--> `save_document_to_bytes()`  [INFERRED]
  crates/pede-ef-render/tests/render_tests.rs → crates/pede-ef-core/src/ops/export.rs
- `mod_manifest_discovery_works()` --calls--> `discover_mods()`  [INFERRED]
  crates/pede-ef-plugin-api/tests/plugin_api_tests.rs → crates/pede-ef-plugin-api/src/mod_manifest.rs
- `embedded_themes_roundtrip()` --calls--> `parse_hex_color()`  [INFERRED]
  crates/pede-ef-plugin-api/tests/plugin_api_tests.rs → crates/pede-ef-plugin-api/src/theme.rs
- `rotate_pages()` --calls--> `read_inherited_int()`  [INFERRED]
  crates/pede-ef-core/src/ops/pages.rs → crates/pede-ef-core/src/mmap_doc.rs

## Import Cycles
- 2-file cycle: `crates/pede-ef-ui/src/presentation.rs -> crates/pede-ef-ui/src/state.rs -> crates/pede-ef-ui/src/presentation.rs`
- 2-file cycle: `crates/pede-ef-ui/src/print.rs -> crates/pede-ef-ui/src/state.rs -> crates/pede-ef-ui/src/print.rs`

## Communities (234 total, 160 thin omitted)

### Community 0 - "String"
Cohesion: 0.07
Nodes (55): atomic_write(), AddImageReq, AddLinkReq, AddShapeReq, AddSignatureReq, AddSvgReq, AddTextBoxReq, AddWatermarkReq (+47 more)

### Community 1 - "ocr.rs"
Cohesion: 0.15
Nodes (20): arrange_and_style_ocr_blocks(), available_ocr_languages(), BoxOcrResult, BoxOcrWord, HybridRenderer, infer_ocr_font_name(), OcrAtlasFieldMeta, OcrOptions (+12 more)

### Community 2 - "pede-ef-render/src/lib.rs"
Cohesion: 0.07
Nodes (27): AlignEdge, candidate_pdfium_paths(), compute_layer_permutation(), ExtractedVisualImage, fnv1a_sample_hash(), HybridRenderer, ImageExtractMode, LayerOrderOp (+19 more)

### Community 3 - "fs_props.rs"
Cohesion: 0.10
Nodes (28): CloseHandle(), CreateFileW(), FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_ALL (+20 more)

### Community 4 - "scan.rs"
Cohesion: 0.12
Nodes (24): adjust_bc(), apply_clarity_and_unsharp(), apply_scan_filter(), build_integral(), colorful_dark_bordered_poster_auto_frames_and_avoids_cyan_cast(), cubic_weight(), despeckle_binary_mask(), detect_document_quad_finds_synthetic_sheet() (+16 more)

### Community 5 - "PanelId"
Cohesion: 0.06
Nodes (14): PanelId, default_dock_target_for(), default_popout_size(), DockViewer, DockViewer<'a>, LayoutAction, open_panel_with_target_supports_popout_and_edge_docking(), PanelOpenTarget (+6 more)

### Community 6 - "PdfDocumentHandle"
Cohesion: 0.08
Nodes (22): DocumentSummary, find_subslice(), obj_to_f64(), ObjectLocation, PageSummary, parse_classic_xref_offsets(), PdfDocumentHandle, read_inherited_box() (+14 more)

### Community 7 - "ops/tables.rs"
Cohesion: 0.11
Nodes (48): assign_frags_row_cells(), borderless_layout_handles_alignment_wrapped_lines_and_colspan(), build_table_from_rows(), build_worksheet_xml(), CellFrag, cluster_coords_asc(), cluster_spans_into_rows(), col_letters() (+40 more)

### Community 8 - "pede-ef-plugin-api/src/theme.rs"
Cohesion: 0.09
Nodes (12): BackgroundFit, parse_hex_color(), Rgba8, ThemeBackgrounds, ThemeColors, ThemeError, ThemeMetrics, ThemeMode (+4 more)

### Community 9 - "ThemeManager"
Cohesion: 0.10
Nodes (6): color_with_alpha(), extract_sfnt_codepoints(), portable_root(), scan_theme_dir(), SystemFontStyle, ThemeManager

### Community 10 - "panels/pages.rs"
Cohesion: 0.14
Nodes (23): delete_pages(), extract_pages(), find_pages_root_id(), Orientation, reorder_pages(), resize_pages(), ResizeMode, rotate_pages() (+15 more)

### Community 11 - "fonts.rs"
Cohesion: 0.10
Nodes (34): analyze_font_charset_and_format(), build_handoff_html(), build_specimen_string(), build_specimen_svg(), collect_page_font_samples(), detect_sfnt_extension(), draw_bitmap_text(), evaluate_keyboard_languages() (+26 more)

### Community 12 - "svg.rs"
Cohesion: 0.11
Nodes (35): add_svg_to_page(), apply_decl(), arc_segments_end_at_target(), arc_to_beziers(), collect_gradients(), ellipse_segs(), emit_segs(), extract_css_rules() (+27 more)

### Community 13 - "RenderWorker"
Cohesion: 0.12
Nodes (4): RenderJob, RenderOutput, RenderPriority, RenderWorker

### Community 14 - "scanner.rs"
Cohesion: 0.16
Nodes (19): render_scan_preview(), active_options(), active_options_mut(), AUTO_CAPTURE_COOLDOWN_SECS, compute_guide_norm_rect(), draw_position_guide(), ensure_staged_thumbnails(), import_photo_dialog() (+11 more)

### Community 16 - "render_tests.rs"
Cohesion: 0.14
Nodes (11): build_pdf_file(), mcp_router_lists_all_tools_and_runs_end_to_end(), inspect_visual_objects_original_font_edit_and_figma_transforms(), layer_reordering_all_image_exports_and_ocr_arrangement(), make_sample_pdf(), make_text_and_path_pdf(), moving_clipped_object_does_not_crop_pixels(), render_page_tile_thumbnail_and_lru_budget() (+3 more)

### Community 17 - "ops/formulas.rs"
Cohesion: 0.16
Nodes (25): expr_to_mathml_inner(), extract_formulas_from_spans(), ExtractedFormula, format_formula(), FormulaFormat, FormulaSpan, latex_to_asciimath(), latex_to_mathml() (+17 more)

### Community 18 - "ShortcutRegistry"
Cohesion: 0.12
Nodes (9): capture_pressed_chord(), def_entry(), egui_key_to_name(), KeyChord, normalize_key_name(), shortcut_registry_custom_conflict_and_roundtrip(), ShortcutEntry, ShortcutRegistry (+1 more)

### Community 19 - "state.rs"
Cohesion: 0.08
Nodes (24): WatermarkAnchor, ActiveTool, ClipboardItem, ClipboardItemKind, DisplayPrefs, DocumentTabSnapshot, DocumentViewPane, FindMatch (+16 more)

### Community 20 - "app.rs"
Cohesion: 0.09
Nodes (7): PedeEfApp, show_add_link_modal(), show_calibrate_modal(), show_code_scan_modal(), LaunchOptions, run_gui(), run_gui_with_options()

### Community 21 - "images.rs"
Cohesion: 0.20
Nodes (22): add_image_to_page(), apply_mat(), collect_images_from_res_dict(), collect_page_image_xobjects(), decode_stream_to_rgba(), describe_color_space(), describe_filter(), embed_image_xobject() (+14 more)

### Community 22 - "text.rs"
Cohesion: 0.19
Nodes (6): list_page_text_runs(), mul_mat(), TextAlign, TextBoxSpec, TextRunInfo, wrap_text()

### Community 23 - "print.rs"
Cohesion: 0.08
Nodes (28): BitmapInfoHeader, CellPlacementMm, DM_COLLATE, DM_COLOR, DM_COPIES, DM_DUPLEX, DM_IN_BUFFER, DM_ORIENTATION (+20 more)

### Community 25 - "execute_print_job"
Cohesion: 0.15
Nodes (20): ClosePrinter(), CreateDCW(), CreatePen(), DeleteDC(), DeleteObject(), DocumentPropertiesW(), EndDoc(), EndPage() (+12 more)

### Community 26 - "ScanQuad"
Cohesion: 0.36
Nodes (7): detect_document_quad(), detect_hough_quad(), detect_otsu_quad(), ScanQuad, score_quad_candidate(), smooth_quad(), target_dimensions_for_quad()

### Community 27 - "toolbar.rs"
Cohesion: 0.17
Nodes (19): danger_icon_button(), icon_button(), IconKind, tool_button(), pack_toolbar_rows(), pack_toolbar_rows_wraps_without_exceeding_width(), render_dock_group(), render_edit_group() (+11 more)

### Community 28 - "links.rs"
Cohesion: 0.27
Nodes (11): add_link(), apply_target_to_dict(), LinkTarget, list_page_links(), parse_dest(), parse_link_target(), PdfLinkInfo, remove_link() (+3 more)

### Community 30 - "RgbaImage"
Cohesion: 0.31
Nodes (9): average_aligned_frames(), average_aligned_frames_reduces_noise(), downsample_luma_thumb(), estimate_luma_background(), frame_motion_score(), frame_sharpness_score(), ProcessedScan, capture_current_live_frame() (+1 more)

### Community 31 - "ScanProcessOptions"
Cohesion: 0.32
Nodes (4): encode_processed_scan(), process_scan_frame(), ScanFilterPreset, ScanProcessOptions

### Community 32 - "find_replace.rs"
Cohesion: 0.22
Nodes (13): apply_replace_image(), apply_replace_text(), apply_replace_vector_color(), color_close(), delete_all_matches(), is_bg_rect(), jump_to_match(), matches_object() (+5 more)

### Community 33 - "small_icon_button"
Cohesion: 0.29
Nodes (4): draw_icon(), small_icon_button(), show_clipboard_panel(), show_history_panel()

### Community 34 - "egui"
Cohesion: 0.13
Nodes (4): LayerCtxAction, MCP_TOOLS, McpToolDoc, Outline & Merged-Cell Table Extractor Architecture

### Community 35 - "page_id_at"
Cohesion: 0.20
Nodes (17): remove_image_from_page(), append_page_operations(), collect_page_resource_dicts(), decode_pdf_string(), ensure_page_resources_dict(), ensure_resource_subdict(), ensure_standard_font(), page_dimensions_pt() (+9 more)

### Community 36 - "show_print_modal"
Cohesion: 0.17
Nodes (12): build_print_instructions(), build_print_sheets(), DuplexMode, expand_copies(), filter_sheets_for_pass(), from_wide_ptr(), parse_custom_print_pages(), PrintPass (+4 more)

### Community 37 - "Option"
Cohesion: 0.31
Nodes (3): draw_rect_outline(), put_px(), render_wireframe_page()

### Community 39 - "widgets.rs"
Cohesion: 0.26
Nodes (10): eval_math_expr(), figma_number_field(), format_num(), format_plain(), parse_expr(), parse_factor(), parse_term(), PickedFontChoice (+2 more)

### Community 40 - "engine_tests.rs"
Cohesion: 0.07
Nodes (42): build_incremental_delta(), export_document(), ExportMode, ExportStats, paths_equal(), save_document_to_bytes(), build_xmp_packet(), detect_pdf_eof_revisions() (+34 more)

### Community 41 - "PrintDialogState"
Cohesion: 0.16
Nodes (7): enumerate_printers(), EnumPrintersW(), GetDefaultPrinterW(), nup_grouping_gaps_and_duplex_mirroring(), print_page_resolution_and_copies(), PrintDialogState, PrinterDeviceInfo

### Community 45 - "RulerUnit"
Cohesion: 0.20
Nodes (4): PaperUnit, .ALL, RulerUnit, .ALL

### Community 47 - "fonts_links_sign_meta.rs"
Cohesion: 0.43
Nodes (3): show_font_specimen_waterfall(), show_glyph_char_grid(), show_sign_panel()

### Community 48 - ".new"
Cohesion: 0.18
Nodes (7): align_selected_measurement_snaps_endpoints_to_object(), default_panel_open_targets(), extract_sfnt_codepoints_reads_synthesized_cmap(), fit_image_placement(), fit_image_placement_preserves_aspect_ratio(), multi_page_selection_tracks_and_clears_across_pages(), ruler_unit_conversions_and_real_scale_zoom_are_exact()

### Community 50 - "pede-ef-app"
Cohesion: 0.73
Nodes (6): pede-ef-app, pede-ef-core, pede-ef-mcp, pede-ef-plugin-api, pede-ef-render, pede-ef-ui

### Community 54 - "canvas.rs"
Cohesion: 0.06
Nodes (72): VisualObjectKind, VisualPageObject, open_add_link_for_selection(), apply_layer_order_action(), apply_object_transform(), apply_style_to_selection(), commit_inline_text_edit(), commit_measure_segment() (+64 more)

### Community 55 - "fs"
Cohesion: 0.18
Nodes (4): find_msvc_rc_candidates(), main(), embedded_themes_roundtrip(), mod_manifest_discovery_works()

### Community 56 - "README.md"
Cohesion: 0.15
Nodes (12): All 49 MCP Tools, Contributing & License, Customization: Themes, Mods & Shortcuts, Download & Release Editions, How It Works (Architecture), Knowledge Graph & AI Contributor Guide, License (Non-Commercial Source-Available), MCP Server Integration (AI Agents) (+4 more)

### Community 58 - "Changelog"
Cohesion: 0.20
Nodes (9): Changelog, Highlights, Highlights, Highlights, Highlights, [v0.1.0] - 2026-12-07, [v0.2.0] - 2026-12-09, [v0.3.0] - 2026-12-15 (+1 more)

### Community 59 - "Contributing to pede-ef"
Cohesion: 0.22
Nodes (9): Contributing to pede-ef, Custom JSON Themes, Drop-In Mods (`mods/<id>/mod.json` or `mods/*.json`), Extending pede-ef, Knowledge Graph & Documentation (Token-Efficient Workflow), License & Contributions, Prerequisites (Windows), Pull Request Checklist (+1 more)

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

### Community 76 - "steps"
Cohesion: 0.07
Nodes (26): runs-on, steps, tag, jobs, build-and-release, name, on, push (+18 more)

### Community 77 - "presentation.rs"
Cohesion: 0.06
Nodes (35): best_available_page_texture(), compute_presentation_render_zoom(), compute_slide_fit_rect(), draw_slide_surface(), draw_strokes(), ensure_links_cached(), enter_exit_restores_previous_fullscreen_state(), fit_rect_preserves_aspect_ratio_and_zoom() (+27 more)

### Community 78 - "apply_watermark"
Cohesion: 0.18
Nodes (7): apply_watermark(), compute_watermark_positions(), ensure_ext_gstate(), WatermarkSource, WatermarkSpec, WatermarkTiling, show_watermark_modal()

### Community 79 - "glyph_font.rs"
Cohesion: 0.22
Nodes (19): approx_char_weight(), assemble_sfnt(), assemble_sfnt_from_contours(), BinaryGlyph, build_cmap_from_pairs(), build_head(), build_hhea(), build_maxp() (+11 more)

### Community 80 - "CommandRegistry"
Cohesion: 0.14
Nodes (5): CommandAction, CommandContext, CommandRegistry, ToolDescriptor, PingAction

### Community 83 - "steps"
Cohesion: 0.10
Nodes (19): env, CARGO_TERM_COLOR, jobs, test-windows, name, on, pull_request, push (+11 more)

### Community 84 - "RenderCache"
Cohesion: 0.18
Nodes (3): CacheStats, RenderCache, TileCacheKey

### Community 86 - "CachedFrame"
Cohesion: 0.19
Nodes (14): CachedFrame, approx_char_weight(), build_glyph_atlas_from_ocr(), clone_background_patch_for_rect(), color_dist(), CroppedGlyphSprite, estimate_border_bg_rgb(), extract_clean_line_crop_png() (+6 more)

### Community 90 - "webcam.rs"
Cohesion: 0.09
Nodes (13): ComMfGuard, enum_activates(), list_devices(), list_webcams(), pick_best_native_type(), read_attr_string(), run_capture_loop(), run_reader_loop() (+5 more)

### Community 91 - "mod_manifest.rs"
Cohesion: 0.32
Nodes (9): discover_mods(), load_mod_from_manifest(), LoadedMod, ModActionPipeline, ModManifest, ModPanelHook, ModShortcutHook, ModToolHook (+1 more)

### Community 93 - "serde"
Cohesion: 0.09
Nodes (6): ProjectManifest, ProjectOpRecord, SafeProject, sha256_file_streaming(), EditHistory, HistoryEntry

### Community 96 - "PaperSize"
Cohesion: 0.18
Nodes (6): collect_references(), merge_pdfs(), MergeInput, MergeSourceSpec, PaperSize, commit_batch_to_pdf()

### Community 98 - "ScannerPanelState"
Cohesion: 0.17
Nodes (3): CodesPanelState, ScannerPanelState, StagedScanPage

### Community 103 - "ops/codes.rs"
Cohesion: 0.09
Nodes (28): barcode_scanning_decodes_code39_and_classifies_content(), build_email_payload(), build_geo_payload(), build_sms_payload(), build_vcard_payload(), build_wifi_payload(), classify_code_text(), code39_pattern() (+20 more)

### Community 122 - "Option"
Cohesion: 0.16
Nodes (4): AtlasTextField, CopiedTextStyle, detect_monitor_physical_ppi(), SelectSimilarMode

### Community 124 - "PrintSettings"
Cohesion: 0.20
Nodes (9): BackSideRotation, compute_sheet_layout(), NUpOrder, PrintOrientation, PrintPaper, PrintRangeMode, PrintScaleMode, PrintSettings (+1 more)

### Community 318 - "branding.rs"
Cohesion: 0.16
Nodes (9): APP_ICON_PNG, embedded_logo_assets_decode_and_invert_with_theme(), ensure_texture(), FULL_LOGO_PNG, show_full_logo(), show_small_logotype(), SMALL_LOGOTYPE_PNG, theme_logo_tint() (+1 more)

### Community 333 - "console_settings.rs"
Cohesion: 0.22
Nodes (6): edit_hex_color(), show_console_panel(), show_ruler_calibration_widget(), show_settings_panel(), optional_color32(), Drop-In Mods, Themes & Shortcut Pipelines

### Community 381 - "panel_section_card"
Cohesion: 0.31
Nodes (6): show_measurements_panel(), show_shortcuts_panel(), panel_empty_state(), panel_section_card(), panel_sub_header(), panel_toolbar_bar()

## Knowledge Gaps
- **123 isolated node(s):** `GENERIC_WRITE_ATTRS`, `FILE_SHARE_ALL`, `OPEN_EXISTING`, `FILE_FLAG_BACKUP_SEMANTICS`, `INVALID_HANDLE` (+118 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 565 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **160 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `AppState` connect `AppState` to `ocr.rs`, `pede-ef-render/src/lib.rs`, `fs_props.rs`, `PanelId`, `PdfDocumentHandle`, `ops/tables.rs`, `ThemeManager`, `panels/pages.rs`, `fonts.rs`, `RenderWorker`, `scanner.rs`, `ops/formulas.rs`, `ShortcutRegistry`, `state.rs`, `app.rs`, `images.rs`, `text.rs`, `print.rs`, `toolbar.rs`, `links.rs`, `RgbaImage`, `find_replace.rs`, `small_icon_button`, `egui`, `show_print_modal`, `widgets.rs`, `engine_tests.rs`, `PrintDialogState`, `RulerUnit`, `fonts_links_sign_meta.rs`, `.new`, `canvas.rs`, `console_settings.rs`, `presentation.rs`, `apply_watermark`, `.log`, `show_mcp_guide_panel`, `RenderCache`, `CachedFrame`, `mod_manifest.rs`, `serde`, `PaperSize`, `ScannerPanelState`, `ops/codes.rs`, `Option`, `panel_section_card`?**
  _High betweenness centrality (0.316) - this node is a cross-community bridge._
- **Why does `RenderCache` connect `RenderCache` to `AppState`, `CachedFrame`?**
  _High betweenness centrality (0.037) - this node is a cross-community bridge._
- **Why does `ThemeManager` connect `ThemeManager` to `AppState`, `pede-ef-plugin-api/src/theme.rs`, `state.rs`?**
  _High betweenness centrality (0.035) - this node is a cross-community bridge._
- **What connects `GENERIC_WRITE_ATTRS`, `FILE_SHARE_ALL`, `OPEN_EXISTING` to the rest of the system?**
  _123 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `String` be split into smaller, more focused modules?**
  _Cohesion score 0.07116852613035819 - nodes in this community are weakly interconnected._
- **Should `pede-ef-render/src/lib.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06635802469135803 - nodes in this community are weakly interconnected._
- **Should `fs_props.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.1036036036036036 - nodes in this community are weakly interconnected._