# Graph Report - Projek PDF  (2026-12-21)

## Corpus Check
- 98 files · ~162,529 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 7 file(s) not represented in the graph (top: (none) 3, .toml 1, .mdc 1)

## Summary
- 2638 nodes · 5924 edges · 400 communities (110 shown, 290 thin omitted)
- Extraction: 91% EXTRACTED · 9% INFERRED · 0% AMBIGUOUS · INFERRED: 553 edges (avg confidence: 0.84)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `b750f649`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- ok_json
- ocr.rs
- HybridRenderer
- fs_props.rs
- .with_doc_and_save
- WorkspaceLayout
- PdfDocumentHandle
- ops/tables.rs
- pede-ef-plugin-api/src/theme.rs
- pede-ef-ui/src/theme.rs
- ops/pages.rs
- fonts.rs
- svg.rs
- worker.rs
- ops/codes.rs
- render_tests.rs
- ops/formulas.rs
- ShortcutRegistry
- state.rs
- .ui
- images.rs
- page_id_at
- print.rs
- .log
- execute_print_job
- guide_about.rs
- toolbar.rs
- images_vectors_fonts_text_links_sign_metadata_and_safe_project
- engine_tests.rs
- .export_bytes_for_target
- find_replace.rs
- parse_hex_color
- to_color32
- ops/watermark.rs
- show_print_modal
- render_wireframe_page
- show_presentation_view
- widgets.rs
- sign.rs
- PrintDialogState
- PageLayoutMode
- NUpOrder
- RulerUnit
- metadata.rs
- AppState
- pede-ef-app
- pathbuf
- canvas.rs
- pathbuf
- README.md
- export.rs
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
- IconKind
- SearchCommandId
- pede-ef-mcp/src/lib.rs
- PanelId
- steps
- PresentationState
- mcp_tests.rs
- glyph_font.rs
- btreemap
- CodeGenFormat
- pede-ef-render/src/lib.rs
- steps
- CachedFrame
- LayerOrderOp
- glyph_atlas.rs
- deserialize
- ShapeKind
- show_pages_panel
- presentation.rs
- mod_manifest.rs
- DockViewer<'a>
- serialize
- LayoutAction
- panels/pages.rs
- merge.rs
- PanelOpenTarget
- CodeGenOptions
- Result
- PageImageFormat
- PresentationBackdrop
- CodeContentKind
- scan_codes_in_image
- BatchOp
- TransformHandleKind
- .pdf_replace
- ClipboardItemKind
- PrintPaper
- PaperUnit
- MergeEntrySource
- LayerCtxAction
- ScreenBlank
- ResizeMode
- BackgroundFit
- PrintRangeMode
- FindMatchMode
- OriginalImageFormat
- PresenterTool
- PrintScaleMode
- FindTargetKind
- FindPageScope
- SelectSimilarMode
- MeasureEndpoint
- PrintSettings
- GridTileOrder
- .pdf_add_image
- PedeEfMcpServer
- .pdf_add_text_box
- .pdf_delete_pages
- .pdf_edit_link
- .pdf_rotate_pages

## God Nodes (most connected - your core abstractions)
1. `AppState` - 284 edges
2. `IconKind` - 124 edges
3. `SearchCommandId` - 84 edges
4. `to_color32()` - 65 edges
5. `PanelId` - 63 edges
6. `PedeEfMcpServer` - 60 edges
7. `ok_json()` - 51 edges
8. `small_icon_button()` - 44 edges
9. `HybridRenderer` - 34 edges
10. `PdfDocumentHandle` - 34 edges

## Surprising Connections (you probably didn't know these)
- `moving_clipped_object_does_not_crop_pixels()` --calls--> `save_document_to_bytes()`  [INFERRED]
  crates/pede-ef-render/tests/render_tests.rs → crates/pede-ef-core/src/ops/export.rs
- `reordering_layers_preserves_object_colors()` --calls--> `save_document_to_bytes()`  [INFERRED]
  crates/pede-ef-render/tests/render_tests.rs → crates/pede-ef-core/src/ops/export.rs
- `lookup_page_dims_pt()` --calls--> `page_dimensions_pt()`  [INFERRED]
  crates/pede-ef-ui/src/presentation.rs → crates/pede-ef-core/src/ops/mod.rs
- `ensure_links_cached()` --calls--> `list_page_links()`  [INFERRED]
  crates/pede-ef-ui/src/presentation.rs → crates/pede-ef-core/src/ops/links.rs
- `show_presentation_view()` --calls--> `to_color32()`  [INFERRED]
  crates/pede-ef-ui/src/presentation.rs → crates/pede-ef-ui/src/theme.rs

## Import Cycles
- 1-file cycle: `crates/pede-ef-ui/src/widgets.rs -> crates/pede-ef-ui/src/widgets.rs`
- 1-file cycle: `crates/pede-ef-ui/src/panels/guide_about.rs -> crates/pede-ef-ui/src/panels/guide_about.rs`
- 1-file cycle: `crates/pede-ef-ui/src/panels/toolbar.rs -> crates/pede-ef-ui/src/panels/toolbar.rs`
- 2-file cycle: `crates/pede-ef-ui/src/presentation.rs -> crates/pede-ef-ui/src/state.rs -> crates/pede-ef-ui/src/presentation.rs`
- 2-file cycle: `crates/pede-ef-ui/src/print.rs -> crates/pede-ef-ui/src/state.rs -> crates/pede-ef-ui/src/print.rs`
- 2-file cycle: `crates/pede-ef-render/src/lib.rs -> crates/pede-ef-render/src/ocr.rs -> crates/pede-ef-render/src/lib.rs`
- 2-file cycle: `crates/pede-ef-render/src/lib.rs -> crates/pede-ef-render/src/worker.rs -> crates/pede-ef-render/src/lib.rs`
- 3-file cycle: `crates/pede-ef-render/src/glyph_font.rs -> crates/pede-ef-render/src/ocr.rs -> crates/pede-ef-render/src/lib.rs -> crates/pede-ef-render/src/glyph_font.rs`
- 3-file cycle: `crates/pede-ef-render/src/glyph_atlas.rs -> crates/pede-ef-render/src/ocr.rs -> crates/pede-ef-render/src/lib.rs -> crates/pede-ef-render/src/glyph_atlas.rs`

## Communities (400 total, 290 thin omitted)

### Community 0 - "ok_json"
Cohesion: 0.22
Nodes (5): save_document_to_bytes(), atomic_write(), ok_json(), PageTargetReq, TargetReq

### Community 1 - "ocr.rs"
Cohesion: 0.11
Nodes (19): arrange_and_style_ocr_blocks(), BoxOcrResult, BoxOcrWord, infer_ocr_font_name(), OcrMode, ApproximateFont, CroppedGlyphAtlas, GenerateVectorFont (+11 more)

### Community 2 - "HybridRenderer"
Cohesion: 0.11
Nodes (10): HybridRenderer, pick_builtin_pdfium_font(), recenter_object(), RenderError, Core, Render, restore_obj_paint(), SavedObjPaint (+2 more)

### Community 3 - "fs_props.rs"
Cohesion: 0.10
Nodes (27): CloseHandle(), CreateFileW(), FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_ALL (+19 more)

### Community 4 - ".with_doc_and_save"
Cohesion: 0.10
Nodes (15): build_xmp_packet(), PdfMetadata, read_metadata(), write_metadata(), large_500_page_mmap_and_incremental_export(), AddLinkReq, AddSvgReq, ImagesToPagesReq (+7 more)

### Community 6 - "PdfDocumentHandle"
Cohesion: 0.06
Nodes (33): DocumentSummary, find_subslice(), obj_to_f64(), ObjectLocation, Compressed, Uncompressed, PageSummary, parse_classic_xref_offsets() (+25 more)

### Community 7 - "ops/tables.rs"
Cohesion: 0.08
Nodes (50): assign_frags_row_cells(), borderless_layout_handles_alignment_wrapped_lines_and_colspan(), build_table_from_rows(), build_worksheet_xml(), CellFrag, cluster_coords_asc(), cluster_spans_into_rows(), col_letters() (+42 more)

### Community 8 - "pede-ef-plugin-api/src/theme.rs"
Cohesion: 0.12
Nodes (10): ThemeBackgrounds, ThemeColors, ThemeMetrics, ThemeMode, Dark, Light, ThemeOpacity, ThemeSpec (+2 more)

### Community 9 - "pede-ef-ui/src/theme.rs"
Cohesion: 0.10
Nodes (3): color_with_alpha(), SystemFontStyle, ThemeManager

### Community 10 - "ops/pages.rs"
Cohesion: 0.17
Nodes (18): read_inherited_int(), page_ids(), delete_pages(), extract_pages(), find_pages_root_id(), PaperSize, A3, A4 (+10 more)

### Community 11 - "fonts.rs"
Cohesion: 0.10
Nodes (33): analyze_font_charset_and_format(), build_handoff_html(), build_specimen_string(), build_specimen_svg(), collect_page_font_samples(), detect_sfnt_extension(), draw_bitmap_text(), evaluate_keyboard_languages() (+25 more)

### Community 12 - "svg.rs"
Cohesion: 0.10
Nodes (43): add_svg_to_page(), apply_decl(), arc_segments_end_at_target(), arc_to_beziers(), collect_gradients(), ellipse_segs(), emit_segs(), extract_css_rules() (+35 more)

### Community 13 - "worker.rs"
Cohesion: 0.12
Nodes (6): RenderJob, RenderOutput, RenderPriority, Thumbnail, ViewportTile, RenderWorker

### Community 15 - "ops/codes.rs"
Cohesion: 0.24
Nodes (8): build_email_payload(), build_geo_payload(), build_sms_payload(), build_vcard_payload(), build_wifi_payload(), code39_pattern(), render_code39_png(), show_generate_tab()

### Community 16 - "render_tests.rs"
Cohesion: 0.08
Nodes (23): compute_layer_permutation(), ImageExtractMode, ProcessedTransparent, ProcessedWhiteBg, RawOriginal, ObjectTransform, Align, Delete (+15 more)

### Community 17 - "ops/formulas.rs"
Cohesion: 0.13
Nodes (31): expr_to_mathml_inner(), extract_formulas_from_spans(), ExtractedFormula, format_formula(), FormulaFormat, AsciiMath, Latex, MathMl (+23 more)

### Community 18 - "ShortcutRegistry"
Cohesion: 0.13
Nodes (9): capture_pressed_chord(), def_entry(), egui_key_to_name(), KeyChord, normalize_key_name(), shortcut_registry_custom_conflict_and_roundtrip(), ShortcutEntry, ShortcutRegistry (+1 more)

### Community 19 - "state.rs"
Cohesion: 0.09
Nodes (10): ImagePlacement, OcrAtlasFieldMeta, AtlasTextField, CopiedTextStyle, fit_image_placement(), fit_image_placement_preserves_aspect_ratio(), GeneratedVectorFont, MeasureSegment (+2 more)

### Community 20 - ".ui"
Cohesion: 0.07
Nodes (22): PedeEfApp, show_add_link_modal(), show_calibrate_modal(), show_code_scan_modal(), APP_ICON_PNG, embedded_logo_assets_decode_and_invert_with_theme(), ensure_texture(), FULL_LOGO_PNG (+14 more)

### Community 21 - "images.rs"
Cohesion: 0.22
Nodes (21): Stream, add_image_to_page(), apply_mat(), collect_images_from_res_dict(), collect_page_image_xobjects(), decode_stream_to_rgba(), describe_color_space(), describe_filter() (+13 more)

### Community 22 - "page_id_at"
Cohesion: 0.19
Nodes (15): remove_image_from_page(), page_id_at(), add_text_box(), edit_text_run(), is_font_cid_or_subset(), list_page_text_runs(), mul_mat(), TextAlign (+7 more)

### Community 23 - "print.rs"
Cohesion: 0.07
Nodes (29): BitmapInfoHeader, CellPlacementMm, DM_COLLATE, DM_COLOR, DM_COPIES, DM_DUPLEX, DM_IN_BUFFER, DM_ORIENTATION (+21 more)

### Community 24 - ".log"
Cohesion: 0.06
Nodes (10): AlignEdge, Bottom, CenterH, CenterV, Left, Right, Top, default_panel_open_targets() (+2 more)

### Community 25 - "execute_print_job"
Cohesion: 0.18
Nodes (20): ClosePrinter(), CreateDCW(), CreatePen(), DeleteDC(), DeleteObject(), DocumentPropertiesW(), EndDoc(), EndPage() (+12 more)

### Community 26 - "guide_about.rs"
Cohesion: 0.06
Nodes (34): execute_command_id(), execute_search_command_headless(), filter_search_commands(), GUIDE_SECTIONS, GuideSection, ribbon_search_filters_tools_panels_ocr_and_help(), SEARCH_COMMANDS, SearchCommandSpec (+26 more)

### Community 27 - "toolbar.rs"
Cohesion: 0.17
Nodes (18): draw_icon(), icon_button(), tool_button(), pack_toolbar_rows(), pack_toolbar_rows_wraps_without_exceeding_width(), render_dock_group(), render_edit_group(), render_group_box() (+10 more)

### Community 28 - "images_vectors_fonts_text_links_sign_metadata_and_safe_project"
Cohesion: 0.26
Nodes (15): add_link(), apply_target_to_dict(), LinkTarget, GoToPage, Other, Uri, list_page_links(), parse_dest() (+7 more)

### Community 29 - "engine_tests.rs"
Cohesion: 0.12
Nodes (5): build_rich_fixture_pdf(), make_jpeg_bytes(), make_png_bytes(), merge_pdfs_combines_documents_and_images(), temp_dir()

### Community 30 - ".export_bytes_for_target"
Cohesion: 0.12
Nodes (9): AddShapeReq, ChangeTextFontReq, ExportPageImageReq, InspectVisualReq, MeasureReq, OcrPageReq, ReorderLayersReq, ScanCodesReq (+1 more)

### Community 32 - "find_replace.rs"
Cohesion: 0.19
Nodes (19): VisualObjectKind, Form, Image, Path, Text, apply_replace_image(), apply_replace_text(), apply_replace_vector_color() (+11 more)

### Community 33 - "parse_hex_color"
Cohesion: 0.27
Nodes (7): parse_hex_color(), Rgba8, ThemeError, InvalidColor, Io, Json, embedded_themes_roundtrip()

### Community 34 - "to_color32"
Cohesion: 0.08
Nodes (31): copy_text_to_clipboard(), danger_icon_button(), small_icon_button(), show_clipboard_panel(), show_history_panel(), show_codes_panel(), show_scan_decode_tab(), edit_hex_color() (+23 more)

### Community 35 - "ops/watermark.rs"
Cohesion: 0.18
Nodes (21): append_page_operations(), collect_page_resource_dicts(), ensure_page_resources_dict(), ensure_resource_subdict(), ensure_standard_font(), page_dimensions_pt(), page_media_box(), prepend_page_operations() (+13 more)

### Community 36 - "show_print_modal"
Cohesion: 0.14
Nodes (15): build_print_instructions(), build_print_sheets(), DuplexMode, AutoLongEdge, AutoShortEdge, ManualLongEdge, ManualShortEdge, Simplex (+7 more)

### Community 37 - "render_wireframe_page"
Cohesion: 0.31
Nodes (3): draw_rect_outline(), put_px(), render_wireframe_page()

### Community 38 - "show_presentation_view"
Cohesion: 0.19
Nodes (12): best_available_page_texture(), compute_slide_fit_rect(), draw_slide_surface(), draw_strokes(), fit_rect_preserves_aspect_ratio_and_zoom(), lookup_page_dims_pt(), navigate_to_slide(), pdf_link_to_screen_rect() (+4 more)

### Community 39 - "widgets.rs"
Cohesion: 0.23
Nodes (12): eval_math_expr(), figma_number_field(), format_num(), format_plain(), math_expression_evaluator_handles_arithmetic(), panel_sub_header(), parse_expr(), parse_factor() (+4 more)

### Community 40 - "sign.rs"
Cohesion: 0.23
Nodes (15): add_signature(), CatalogSignaturePerms, DigitalSignatureInfo, list_digital_signatures(), prepare_acroform_signature_field(), read_catalog_signature_perms(), remove_digital_signature(), SignatureAppearance (+7 more)

### Community 41 - "PrintDialogState"
Cohesion: 0.24
Nodes (6): enumerate_printers(), EnumPrintersW(), from_wide_ptr(), GetDefaultPrinterW(), PrintDialogState, PrinterDeviceInfo

### Community 43 - "PageLayoutMode"
Cohesion: 0.22
Nodes (8): DocumentTabSnapshot, DocumentViewPane, PageLayoutMode, Grid, Horizontal, Single, Vertical, TabSlot

### Community 44 - "NUpOrder"
Cohesion: 0.33
Nodes (5): NUpOrder, BottomToTopLeftToRight, LeftToRightTopToBottom, RightToLeftTopToBottom, TopToBottomLeftToRight

### Community 45 - "RulerUnit"
Cohesion: 0.22
Nodes (7): RulerUnit, .ALL, Cm, In, Mm, Pt, Px

### Community 46 - "metadata.rs"
Cohesion: 0.16
Nodes (14): parse_local_datetime_to_unix(), detect_pdf_eof_revisions(), extract_pdf_revision_bytes(), format_pdf_date_human(), human_to_pdf_date(), local_now_human(), pdf_date_now(), PdfCatalogAttributes (+6 more)

### Community 48 - "AppState"
Cohesion: 0.11
Nodes (24): ObjectStyleUpdate, open_add_link_for_selection(), trigger_qr_scan_selection(), apply_layer_order_action(), apply_object_transform(), apply_style_to_selection(), commit_inline_text_edit(), copy_image_to_clipboard() (+16 more)

### Community 50 - "pede-ef-app"
Cohesion: 0.73
Nodes (6): pede-ef-app, pede-ef-core, pede-ef-mcp, pede-ef-plugin-api, pede-ef-render, pede-ef-ui

### Community 54 - "canvas.rs"
Cohesion: 0.14
Nodes (38): PageVisualLayout, VisualPageObject, commit_measure_segment(), compute_drag_rotation_deg(), compute_resized_bounds(), draw_box_ocr_overlay(), draw_four_edge_rulers(), draw_measurements() (+30 more)

### Community 56 - "README.md"
Cohesion: 0.15
Nodes (12): All 49 MCP Tools, Contributing & License, Customization: Themes, Mods & Shortcuts, Download & Release Editions, How It Works (Architecture), Knowledge Graph & AI Contributor Guide, License (Non-Commercial Source-Available), MCP Server Integration (AI Agents) (+4 more)

### Community 57 - "export.rs"
Cohesion: 0.14
Nodes (7): build_incremental_delta(), export_document(), ExportMode, CleanRepack, OriginalContextIncremental, ExportStats, paths_equal()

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

### Community 72 - "IconKind"
Cohesion: 0.02
Nodes (99): IconKind, AddImage, AddLink, AlignBottom, AlignCenterH, AlignCenterV, AlignLeft, AlignRight (+91 more)

### Community 73 - "SearchCommandId"
Cohesion: 0.02
Nodes (81): SearchCommandId, AlignBottom, AlignCenterH, AlignCenterV, AlignLeft, AlignRight, AlignTop, BringForward (+73 more)

### Community 74 - "pede-ef-mcp/src/lib.rs"
Cohesion: 0.07
Nodes (18): WatermarkAnchor, BottomLeft, BottomRight, Center, TopLeft, TopRight, ExportReq, ExtractFontReq (+10 more)

### Community 75 - "PanelId"
Cohesion: 0.07
Nodes (22): PanelId, Canvas, Clipboard, Codes, Console, Find, Fonts, Formulas (+14 more)

### Community 76 - "steps"
Cohesion: 0.07
Nodes (26): runs-on, steps, tag, jobs, build-and-release, name, on, push (+18 more)

### Community 77 - "PresentationState"
Cohesion: 0.18
Nodes (7): enter_exit_restores_previous_fullscreen_state(), format_elapsed(), handle_presentation_keyboard(), jump_buffer_parses_one_based_and_clamps(), PresentationState, show_presenter_hud(), undo_and_clear_strokes_per_page()

### Community 79 - "glyph_font.rs"
Cohesion: 0.20
Nodes (20): approx_char_weight(), assemble_sfnt(), assemble_sfnt_from_contours(), BinaryGlyph, build_cmap_from_pairs(), build_head(), build_hhea(), build_maxp() (+12 more)

### Community 80 - "btreemap"
Cohesion: 0.24
Nodes (5): CommandAction, CommandContext, CommandRegistry, ToolDescriptor, PingAction

### Community 81 - "CodeGenFormat"
Cohesion: 0.11
Nodes (16): CodeGenFormat, Aztec, Codabar, Code128, Code39, Code93, DataMatrix, Ean13 (+8 more)

### Community 82 - "pede-ef-render/src/lib.rs"
Cohesion: 0.15
Nodes (10): candidate_pdfium_paths(), ExtractedVisualImage, fnv1a_sample_hash(), PDFIUM_INIT, PDFIUM_INSTANCE, PDFIUM_RAW, render_thumbnail_bytes_preserves_landscape_aspect_ratio(), SendRawBindings (+2 more)

### Community 83 - "steps"
Cohesion: 0.10
Nodes (19): env, CARGO_TERM_COLOR, jobs, test-windows, name, on, pull_request, push (+11 more)

### Community 84 - "CachedFrame"
Cohesion: 0.20
Nodes (3): CacheStats, RenderCache, TileCacheKey

### Community 85 - "LayerOrderOp"
Cohesion: 0.33
Nodes (6): LayerOrderOp, BringForward, BringToFront, MoveToIndex, SendBackward, SendToBack

### Community 86 - "glyph_atlas.rs"
Cohesion: 0.28
Nodes (16): CachedFrame, approx_char_weight(), build_glyph_atlas_from_ocr(), clone_background_patch_for_rect(), color_dist(), CroppedGlyphSprite, estimate_border_bg_rgb(), extract_clean_line_crop_png() (+8 more)

### Community 87 - "deserialize"
Cohesion: 0.16
Nodes (6): default_dock_target_for(), default_popout_size(), DockViewer, open_panel_with_target_supports_popout_and_edge_docking(), PoppedPanelState, predict_target_rect()

### Community 88 - "ShapeKind"
Cohesion: 0.12
Nodes (14): parse_shape_kind(), ShapeKind, Arrow, Diamond, DoubleArrow, Ellipse, Hexagon, Line (+6 more)

### Community 89 - "show_pages_panel"
Cohesion: 0.16
Nodes (21): delete_selected_pages(), duplicate_selected_pages(), execute_page_ctx_action(), insert_image_pages_dialog(), move_single_page_insert(), PageCtxAction, Delete, Duplicate (+13 more)

### Community 90 - "presentation.rs"
Cohesion: 0.14
Nodes (11): compute_presentation_render_zoom(), ensure_links_cached(), HUD_AUTO_HIDE_SECS, JUMP_BUFFER_TIMEOUT_SECS, LASER_TRAIL_SECS, presentation_render_zoom_rounds_to_5_percent_bucket(), step_slide_index(), step_slide_index_respects_bounds_and_looping() (+3 more)

### Community 91 - "mod_manifest.rs"
Cohesion: 0.16
Nodes (13): discover_mods(), load_mod_from_manifest(), LoadedMod, ModActionPipeline, ModManifest, ModPanelHook, ModShortcutHook, ModToolHook (+5 more)

### Community 94 - "LayoutAction"
Cohesion: 0.14
Nodes (12): LayoutAction, DockBack, DockToolbarEdge, FocusOrOpen, OpenFindWindow, OpenWithTarget, PopOut, ToolbarEdge (+4 more)

### Community 95 - "panels/pages.rs"
Cohesion: 0.13
Nodes (8): Orientation, Landscape, Portrait, move_single_page(), parse_page_list(), perform_merge(), render_merge_result_preview(), show_merge_modal()

### Community 96 - "merge.rs"
Cohesion: 0.22
Nodes (8): Result, collect_references(), merge_pdfs(), MergeInput, Document, ImageBytes, Path, MergeSourceSpec

### Community 97 - "PanelOpenTarget"
Cohesion: 0.15
Nodes (8): PanelOpenTarget, DefaultDock, DockBottom, DockCenter, DockLeft, DockRight, DockTop, PopOutWindow

### Community 98 - "CodeGenOptions"
Cohesion: 0.14
Nodes (9): CodeGenOptions, generate_code_image(), GeneratedCode, QrErrorCorrection, H, L, M, Q (+1 more)

### Community 99 - "Result"
Cohesion: 0.18
Nodes (9): CoreError, Image, InvalidStructure, Io, Json, ObjectNotFound, Operation, PageOutOfRange (+1 more)

### Community 100 - "PageImageFormat"
Cohesion: 0.17
Nodes (8): PageImageFormat, Bmp, Ico, Jpeg, Png, Tga, Tiff, WebP

### Community 101 - "PresentationBackdrop"
Cohesion: 0.17
Nodes (11): PresentationBackdrop, .ALL, Black, DarkSlate, White, SlideTransition, .ALL, Fade (+3 more)

### Community 102 - "CodeContentKind"
Cohesion: 0.20
Nodes (9): CodeContentKind, Contact, Email, Geo, Phone, Sms, Text, Url (+1 more)

### Community 103 - "scan_codes_in_image"
Cohesion: 0.27
Nodes (10): barcode_scanning_decodes_code39_and_classifies_content(), classify_code_text(), decode_variant(), DecodedCode, flatten_on_white(), image_dims(), scan_codes_in_bytes(), scan_codes_in_image() (+2 more)

### Community 104 - "BatchOp"
Cohesion: 0.20
Nodes (10): BatchOp, AddLink, AddTextBox, AddWatermarkText, DeletePages, ResizePages, RotatePages, SetMetadata (+2 more)

### Community 105 - "TransformHandleKind"
Cohesion: 0.20
Nodes (10): TransformHandleKind, Bottom, BottomLeft, BottomRight, Left, Right, Rotate, Top (+2 more)

### Community 106 - ".pdf_replace"
Cohesion: 0.40
Nodes (3): mcp_object_matches(), replace_ci(), ReplaceReq

### Community 107 - "ClipboardItemKind"
Cohesion: 0.40
Nodes (5): ClipboardItem, ClipboardItemKind, ExternalImage, ExternalText, PdfObjects

### Community 108 - "PrintPaper"
Cohesion: 0.22
Nodes (7): PrintPaper, A3, A4, A5, Custom, Legal, Letter

### Community 109 - "PaperUnit"
Cohesion: 0.22
Nodes (6): PaperUnit, .ALL, Cm, In, Mm, Pt

### Community 110 - "MergeEntrySource"
Cohesion: 0.40
Nodes (5): MergeEntry, MergeEntrySource, ImageFile, OpenTab, PdfFile

### Community 111 - "LayerCtxAction"
Cohesion: 0.50
Nodes (4): LayerCtxAction, Delete, Duplicate, Order

### Community 112 - "ScreenBlank"
Cohesion: 0.50
Nodes (4): ScreenBlank, Black, None, White

### Community 113 - "ResizeMode"
Cohesion: 0.40
Nodes (5): ResizeMode, CenterKeepScale, FillCrop, Fit, Stretch

### Community 114 - "BackgroundFit"
Cohesion: 0.33
Nodes (5): BackgroundFit, Contain, Cover, Stretch, Tile

### Community 115 - "PrintRangeMode"
Cohesion: 0.33
Nodes (6): PrintRangeMode, All, Current, Custom, Even, Odd

### Community 116 - "FindMatchMode"
Cohesion: 0.33
Nodes (6): FindMatchMode, Color, Content, FontName, FontSize, ObjectName

### Community 117 - "OriginalImageFormat"
Cohesion: 0.40
Nodes (5): OriginalImageFormat, Jp2, Jpeg, Png, Raw

### Community 118 - "PresenterTool"
Cohesion: 0.40
Nodes (5): PresenterTool, Highlighter, Laser, Pen, Pointer

### Community 119 - "PrintScaleMode"
Cohesion: 0.40
Nodes (5): PrintScaleMode, Actual100, CustomPct, FitPrintable, ShrinkOversized

### Community 120 - "FindTargetKind"
Cohesion: 0.40
Nodes (5): FindTargetKind, All, Image, Text, Vector

### Community 121 - "FindPageScope"
Cohesion: 0.50
Nodes (4): FindPageScope, AllPages, CurrentPage, CustomRange

### Community 122 - "SelectSimilarMode"
Cohesion: 0.29
Nodes (5): SelectSimilarMode, SameColor, SameImage, SameTextContent, SameTextFormatting

### Community 123 - "MeasureEndpoint"
Cohesion: 0.50
Nodes (4): MeasureEndpoint, Both, End, Start

### Community 124 - "PrintSettings"
Cohesion: 0.13
Nodes (16): BackSideRotation, Auto, Normal0, Rotate180, compute_sheet_layout(), expand_copies(), nup_grouping_gaps_and_duplex_mirroring(), parse_custom_print_pages() (+8 more)

### Community 125 - "GridTileOrder"
Cohesion: 0.67
Nodes (3): GridTileOrder, ColMajor, RowMajor

### Community 127 - "PedeEfMcpServer"
Cohesion: 0.10
Nodes (9): AddSignatureReq, AddWatermarkReq, EditTextReq, GuideReq, LoadProjectReq, OpenPdfReq, PedeEfMcpServer, run_stdio() (+1 more)

## Knowledge Gaps
- **498 isolated node(s):** `Black`, `DarkSlate`, `White`, `None`, `Fade` (+493 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1154 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **290 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `AppState` connect `AppState` to `ocr.rs`, `HybridRenderer`, `fs_props.rs`, `.with_doc_and_save`, `WorkspaceLayout`, `PdfDocumentHandle`, `ops/tables.rs`, `pede-ef-ui/src/theme.rs`, `ops/pages.rs`, `fonts.rs`, `worker.rs`, `app.rs`, `ops/codes.rs`, `ops/formulas.rs`, `ShortcutRegistry`, `state.rs`, `.ui`, `images.rs`, `page_id_at`, `print.rs`, `.log`, `guide_about.rs`, `toolbar.rs`, `images_vectors_fonts_text_links_sign_metadata_and_safe_project`, `find_replace.rs`, `to_color32`, `ops/watermark.rs`, `show_print_modal`, `show_presentation_view`, `widgets.rs`, `sign.rs`, `PrintDialogState`, `PageLayoutMode`, `RulerUnit`, `metadata.rs`, `fonts_links_sign_meta.rs`, `canvas.rs`, `export.rs`, `pede-ef-mcp/src/lib.rs`, `PanelId`, `PresentationState`, `pede-ef-render/src/lib.rs`, `CachedFrame`, `glyph_atlas.rs`, `ShapeKind`, `show_pages_panel`, `presentation.rs`, `mod_manifest.rs`, `serialize`, `LayoutAction`, `panels/pages.rs`, `PanelOpenTarget`, `CodeGenOptions`, `scan_codes_in_image`, `ClipboardItemKind`, `PaperUnit`, `MergeEntrySource`, `ResizeMode`, `FindMatchMode`, `FindTargetKind`, `FindPageScope`, `SelectSimilarMode`, `MeasureEndpoint`, `GridTileOrder`?**
  _High betweenness centrality (0.246) - this node is a cross-community bridge._
- **Are the 37 inferred relationships involving `to_color32()` (e.g. with `.show_doc_tab_bar()` and `.show_menu_bar()`) actually correct?**
  _`to_color32()` has 37 INFERRED edges - model-reasoned connections that need verification._
- **What connects `Black`, `DarkSlate`, `White` to the rest of the system?**
  _498 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `ocr.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.1076923076923077 - nodes in this community are weakly interconnected._
- **Why does `pede-ef Portable PDF Editor & Automation Suite` connect `pede-ef Portable PDF Editor & Automation Suite` to `fonts.rs`, `ops/codes.rs`, `ops/formulas.rs`, `pathbuf`, `README.md`?**
  _High betweenness centrality (0.045) - this node is a cross-community bridge._
- **Should `HybridRenderer` be split into smaller, more focused modules?**
  _Cohesion score 0.1073170731707317 - nodes in this community are weakly interconnected._
- **Why does `IconKind` connect `IconKind` to `find_replace.rs`, `to_color32`, `presentation.rs`, `app.rs`, `fonts_links_sign_meta.rs`, `AppState`, `canvas.rs`, `guide_about.rs`, `toolbar.rs`, `panels/pages.rs`?**
  _High betweenness centrality (0.043) - this node is a cross-community bridge._