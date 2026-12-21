use crate::app::{open_add_link_for_selection, trigger_qr_scan_selection};
use crate::branding::show_small_logotype;
use crate::icons::{small_icon_button, IconKind};
use crate::state::{
    fit_image_placement, ActiveTool, AppState, CopiedTextStyle, DocumentViewPane, GridTileOrder,
    HandleDragState, MeasureSegment, MultiViewSplit, PageLayoutMode, RulerUnit, SelectMode,
    SelectSimilarMode, TransformHandleKind,
};
use crate::theme::to_color32;
use crate::widgets::draw_drop_overlay;
use eframe::egui;
use pede_ef_core::ops::images::{add_image_to_page, extract_image_rgba};
use pede_ef_core::ops::page_dimensions_pt;
use pede_ef_core::ops::sign::{add_signature, SignatureAppearance, SignatureOptions};
use pede_ef_core::ops::text::{add_text_box, TextAlign, TextBoxSpec};
use pede_ef_core::ops::vectors::export_vector_to_svg;
use pede_ef_render::{
    AlignEdge, ImageExtractMode, LayerOrderOp, ObjectStyleUpdate, ObjectTransform, OcrMode,
    ShapeKind, ShapeSpec, TileCacheKey, VisualObjectKind, VisualPageObject,
};
use std::collections::BTreeSet;

pub fn apply_layer_order_action(state: &mut AppState, op: LayerOrderOp, label: &str) {
    let indices = state.active_selected_indices();
    if indices.is_empty() {
        return;
    }
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    match state
        .renderer
        .apply_layer_order(&bytes, state.active_page, &indices, op)
    {
        Ok((new_bytes, updated_sel)) => {
            state.selected_visual_objects = updated_sel.iter().copied().collect();
            state.selected_visual_object_index = updated_sel.last().copied();
            state.apply_pdfium_mutation(label, new_bytes);
        }
        Err(e) => state.log(format!("Layer reorder failed ({label}): {e}")),
    }
}

fn page_pdf_to_screen(
    page_rect: egui::Rect,
    ph_pt: f64,
    px_per_pt: f64,
    bx: f64,
    by: f64,
    bw: f64,
    bh: f64,
) -> egui::Rect {
    let x0 = page_rect.min.x + (bx * px_per_pt) as f32;
    let x1 = page_rect.min.x + ((bx + bw) * px_per_pt) as f32;
    let y0 = page_rect.min.y + ((ph_pt - (by + bh)) * px_per_pt) as f32;
    let y1 = page_rect.min.y + ((ph_pt - by) * px_per_pt) as f32;
    egui::Rect::from_min_max(
        egui::pos2(x0.min(x1), y0.min(y1)),
        egui::pos2(x0.max(x1), y0.max(y1)),
    )
}

fn page_screen_to_pdf(
    page_rect: egui::Rect,
    ph_pt: f64,
    px_per_pt: f64,
    pos: egui::Pos2,
) -> (f64, f64) {
    let pdf_x = ((pos.x - page_rect.min.x) as f64) / px_per_pt;
    let pdf_y = ph_pt - (((pos.y - page_rect.min.y) as f64) / px_per_pt);
    (pdf_x, pdf_y)
}

pub fn apply_object_transform(state: &mut AppState, transform: ObjectTransform, label: &str) {
    let mut batches: Vec<(usize, Vec<usize>)> = state
        .multi_page_selection
        .iter()
        .filter(|(_, s)| !s.is_empty())
        .map(|(&p, s)| (p, s.iter().copied().collect()))
        .collect();
    if batches.is_empty() {
        let indices = state.active_selected_indices();
        if indices.is_empty() {
            return;
        }
        batches.push((state.active_page, indices));
    }
    let Some(mut cur_bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let mut succeeded = 0usize;
    let mut last_err = None;
    for (pg, indices) in batches {
        match state
            .renderer
            .transform_page_objects(&cur_bytes, pg, &indices, transform.clone())
        {
            Ok(nb) => {
                cur_bytes = nb;
                succeeded += 1;
            }
            Err(e) => last_err = Some(e),
        }
    }
    if succeeded > 0 {
        if matches!(transform, ObjectTransform::Delete) {
            state.clear_transient_selection();
        }
        state.apply_pdfium_mutation(label, cur_bytes);
    } else if let Some(e) = last_err {
        state.log(format!("Transform failed ({label}): {e}"));
    }
}

pub fn apply_style_to_selection(state: &mut AppState, style: &ObjectStyleUpdate, label: &str) {
    let mut batches: Vec<(usize, Vec<usize>)> = state
        .multi_page_selection
        .iter()
        .filter(|(_, s)| !s.is_empty())
        .map(|(&p, s)| (p, s.iter().copied().collect()))
        .collect();
    if batches.is_empty() {
        let indices = state.active_selected_indices();
        if indices.is_empty() {
            return;
        }
        batches.push((state.active_page, indices));
    }
    let Some(mut cur_bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let mut succeeded = 0usize;
    let mut last_err = None;
    for (pg, indices) in batches {
        match state
            .renderer
            .set_objects_style(&cur_bytes, pg, &indices, style)
        {
            Ok(nb) => {
                cur_bytes = nb;
                succeeded += 1;
            }
            Err(e) => last_err = Some(e),
        }
    }
    if succeeded > 0 {
        state.apply_pdfium_mutation(label, cur_bytes);
    } else if let Some(e) = last_err {
        state.log(format!("Style update failed: {e}"));
    }
}

pub fn commit_inline_text_edit(state: &mut AppState) {
    let Some(obj_idx) = state.selected_visual_object_index else {
        return;
    };
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let new_text = state.edit_text_buffer.clone();
    match state.renderer.edit_text_object_in_original_font(
        &bytes,
        state.active_page,
        obj_idx,
        &new_text,
    ) {
        Ok((new_bytes, outcome)) => {
            state.edit_text_buffer = outcome.applied_text.clone();
            if !outcome.missing_chars.is_empty() {
                let missing: String = outcome.missing_chars.iter().collect();
                let msg = format!(
                    "Font '{}' lacked glyphs [{}] -> replaced with blank space(s)",
                    outcome.font_name, missing
                );
                state.missing_glyph_notice = Some(msg.clone());
                state.log(msg);
            } else {
                state.missing_glyph_notice = None;
            }
            state.apply_pdfium_mutation(
                format!("Edited text in original font '{}'", outcome.font_name),
                new_bytes,
            );
            state.inline_edit_active = false;
            state.active_tool = ActiveTool::Select;
        }
        Err(e) => {
            let maybe_run = state.selected_text_idx.or_else(|| {
                state.selected_visual_object().and_then(|vo| {
                    let vt = vo.text.as_deref()?;
                    state.page_text_runs.iter().position(|r| r.text == vt)
                })
            });
            if let Some(run_idx) = maybe_run {
                let before = state.snapshot_before_mutation();
                let page = state.active_page;
                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                    match pede_ef_core::ops::text::edit_text_run(doc, page, run_idx, &new_text) {
                        Ok(()) => {
                            state.missing_glyph_notice = None;
                            state.inline_edit_active = false;
                            state.commit_mutation("Edited text run", before);
                            state.active_tool = ActiveTool::Select;
                            return;
                        }
                        Err(core_err) => {
                            state.log(format!("Text edit failed: {core_err}"));
                            return;
                        }
                    }
                }
            }
            state.log(format!("Text edit failed: {e}"));
        }
    }
}

pub fn copy_text_formatting(state: &mut AppState) {
    let Some(vo) = state.selected_visual_object().cloned() else {
        return;
    };
    if vo.kind != VisualObjectKind::Text {
        return;
    }
    state.copied_text_style = Some(CopiedTextStyle {
        font_name: vo.font_name.unwrap_or_else(|| "Helvetica".into()),
        font_size_pt: vo.font_size_pt.unwrap_or(12.0),
        fill_rgba: vo.fill_rgba,
    });
    state.log("Copied text formatting");
}

pub fn paste_text_formatting(state: &mut AppState) {
    let Some(fmt) = state.copied_text_style.clone() else {
        return;
    };
    let text_ids: Vec<usize> = state
        .visual_layout
        .objects
        .iter()
        .filter(|o| {
            state.selected_visual_objects.contains(&o.object_index)
                && o.kind == VisualObjectKind::Text
        })
        .map(|o| o.object_index)
        .collect();
    if text_ids.is_empty() {
        return;
    }
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let upd = ObjectStyleUpdate {
        fill_rgba: fmt.fill_rgba,
        fill_enabled: None,
        stroke_rgba: None,
        stroke_enabled: None,
        stroke_width_pt: None,
        font_size_pt: Some(fmt.font_size_pt),
    };
    match state
        .renderer
        .set_objects_style(&bytes, state.active_page, &text_ids, &upd)
    {
        Ok(new_bytes) => {
            state.apply_pdfium_mutation(
                format!("Pasted text style ({:.1}pt)", fmt.font_size_pt),
                new_bytes,
            );
        }
        Err(e) => state.log(format!("Paste text style failed: {e}")),
    }
}

pub fn show_canvas(ui: &mut egui::Ui, state: &mut AppState) {
    let bg = to_color32(&state.theme.active.colors.canvas_bg);
    let accent = to_color32(&state.theme.active.colors.accent);

    egui::Frame::NONE.fill(bg).show(ui, |ui| {
        if state.handle.is_none() {
            let avail = ui.available_rect_before_wrap();
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    show_small_logotype(ui, &state.theme.active, 44.0)
                        .on_hover_text("pede-ef - pdf editor");
                    ui.add_space(6.0);
                    ui.heading("pede-ef - pdf editor");
                    ui.label("Open a PDF (Ctrl+O), drop any PDF / .pedeef / SVG / image here, or create a blank PDF.");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Open PDF...").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("PDF / Project", &["pdf", "pedeef"])
                                .pick_file()
                            {
                                state.open_path(&p);
                            }
                        }
                        if ui
                            .button("Open & Present...")
                            .on_hover_text("Open a PDF and immediately start fullscreen Presentation Mode")
                            .clicked()
                        {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("PDF / Project", &["pdf", "pedeef"])
                                .pick_file()
                            {
                                state.open_path(&p);
                                if state.handle.is_some() {
                                    state.start_presentation(false);
                                }
                            }
                        }
                        if ui.button("New Blank PDF").clicked() {
                            state.new_blank_pdf();
                        }
                        if ui.button("Combine PDFs & Images...").clicked() {
                            state.show_merge_modal = true;
                        }
                    });
                });
            });
            if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
                draw_drop_overlay(
                    ui,
                    avail.shrink(12.0),
                    accent,
                    "Drop to Open in This Tab",
                    "Supports PDF files and .pedeef Safe Projects",
                );
            }
            return;
        }

        handle_canvas_shortcuts(ui.ctx(), state);

        // Ensure doc_views matches current split count & stays synchronized with active pane
        sync_document_views(state);

        // Top compact Document Layout & Multi-View bar
        show_document_view_bar(ui, state, accent);

        match state.multi_view_split {
            MultiViewSplit::Single => {
                show_active_canvas_pane(ui, state, accent);
                sync_back_active_pane(state);
            }
            MultiViewSplit::SideBySide => {
                let avail = ui.available_rect_before_wrap();
                let rx = state.split_ratio_x.clamp(0.15, 0.85);
                let mid = avail.left() + avail.width() * rx;
                let half_gap = 3.0;
                let left = egui::Rect::from_min_max(avail.min, egui::pos2(mid - half_gap, avail.max.y));
                let right = egui::Rect::from_min_max(egui::pos2(mid + half_gap, avail.min.y), avail.max);
                render_split_pane(ui, state, accent, 0, left);
                render_split_pane(ui, state, accent, 1, right);
                let splitter = egui::Rect::from_min_max(
                    egui::pos2(mid - half_gap, avail.min.y),
                    egui::pos2(mid + half_gap, avail.max.y),
                );
                let sresp = ui.interact(splitter, ui.scope_id().with("split_h"), egui::Sense::drag());
                if sresp.hovered() || sresp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    ui.painter().rect_filled(splitter, 0.0, accent.linear_multiply(0.55));
                }
                if sresp.dragged() {
                    if let Some(pos) = sresp.interact_pointer_pos() {
                        state.split_ratio_x =
                            ((pos.x - avail.left()) / avail.width().max(1.0)).clamp(0.15, 0.85);
                    }
                }
                ui.allocate_rect(avail, egui::Sense::hover());
            }
            MultiViewSplit::TopBottom => {
                let avail = ui.available_rect_before_wrap();
                let ry = state.split_ratio_y.clamp(0.15, 0.85);
                let mid = avail.top() + avail.height() * ry;
                let half_gap = 3.0;
                let top = egui::Rect::from_min_max(avail.min, egui::pos2(avail.max.x, mid - half_gap));
                let bot = egui::Rect::from_min_max(egui::pos2(avail.min.x, mid + half_gap), avail.max);
                render_split_pane(ui, state, accent, 0, top);
                render_split_pane(ui, state, accent, 1, bot);
                let splitter = egui::Rect::from_min_max(
                    egui::pos2(avail.min.x, mid - half_gap),
                    egui::pos2(avail.max.x, mid + half_gap),
                );
                let sresp = ui.interact(splitter, ui.scope_id().with("split_v"), egui::Sense::drag());
                if sresp.hovered() || sresp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    ui.painter().rect_filled(splitter, 0.0, accent.linear_multiply(0.55));
                }
                if sresp.dragged() {
                    if let Some(pos) = sresp.interact_pointer_pos() {
                        state.split_ratio_y =
                            ((pos.y - avail.top()) / avail.height().max(1.0)).clamp(0.15, 0.85);
                    }
                }
                ui.allocate_rect(avail, egui::Sense::hover());
            }
            MultiViewSplit::Quad => {
                let avail = ui.available_rect_before_wrap();
                let rx = state.split_ratio_x.clamp(0.15, 0.85);
                let ry = state.split_ratio_y.clamp(0.15, 0.85);
                let cx = avail.left() + avail.width() * rx;
                let cy = avail.top() + avail.height() * ry;
                let half_gap = 3.0;
                let rects = [
                    egui::Rect::from_min_max(avail.min, egui::pos2(cx - half_gap, cy - half_gap)),
                    egui::Rect::from_min_max(
                        egui::pos2(cx + half_gap, avail.min.y),
                        egui::pos2(avail.max.x, cy - half_gap),
                    ),
                    egui::Rect::from_min_max(
                        egui::pos2(avail.min.x, cy + half_gap),
                        egui::pos2(cx - half_gap, avail.max.y),
                    ),
                    egui::Rect::from_min_max(egui::pos2(cx + half_gap, cy + half_gap), avail.max),
                ];
                for (v_idx, rect) in rects.into_iter().enumerate() {
                    render_split_pane(ui, state, accent, v_idx, rect);
                }
                let h_bar = egui::Rect::from_min_max(
                    egui::pos2(cx - half_gap, avail.min.y),
                    egui::pos2(cx + half_gap, avail.max.y),
                );
                let v_bar = egui::Rect::from_min_max(
                    egui::pos2(avail.min.x, cy - half_gap),
                    egui::pos2(avail.max.x, cy + half_gap),
                );
                let hr = ui.interact(h_bar, ui.scope_id().with("quad_split_x"), egui::Sense::drag());
                let vr = ui.interact(v_bar, ui.scope_id().with("quad_split_y"), egui::Sense::drag());
                if hr.hovered() || hr.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    ui.painter().rect_filled(h_bar, 0.0, accent.linear_multiply(0.55));
                }
                if vr.hovered() || vr.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    ui.painter().rect_filled(v_bar, 0.0, accent.linear_multiply(0.55));
                }
                if hr.dragged() {
                    if let Some(pos) = hr.interact_pointer_pos() {
                        state.split_ratio_x =
                            ((pos.x - avail.left()) / avail.width().max(1.0)).clamp(0.15, 0.85);
                    }
                }
                if vr.dragged() {
                    if let Some(pos) = vr.interact_pointer_pos() {
                        state.split_ratio_y =
                            ((pos.y - avail.top()) / avail.height().max(1.0)).clamp(0.15, 0.85);
                    }
                }
                ui.allocate_rect(avail, egui::Sense::hover());
            }
        }
    });
}

fn sync_document_views(state: &mut AppState) {
    let needed = match state.multi_view_split {
        MultiViewSplit::Single => 1,
        MultiViewSplit::SideBySide | MultiViewSplit::TopBottom => 2,
        MultiViewSplit::Quad => 4,
    };
    let page_count = state.page_count().max(1);
    while state.doc_views.len() < needed {
        let next_pg = (state.active_page + state.doc_views.len()).min(page_count - 1);
        state.doc_views.push(DocumentViewPane {
            page_index: next_pg,
            zoom: state.zoom,
            pan_offset: egui::Vec2::ZERO,
            layout_mode: state.doc_layout_mode,
            grid_cols: state.doc_grid_cols,
        });
    }
    if state.active_view_idx >= needed {
        state.active_view_idx = 0;
    }
    if let Some(active) = state.doc_views.get_mut(state.active_view_idx) {
        active.page_index = state.active_page.min(page_count - 1);
        active.zoom = state.zoom;
        active.pan_offset = state.pan_offset;
        active.layout_mode = state.doc_layout_mode;
        active.grid_cols = state.doc_grid_cols;
    }
    for v in &mut state.doc_views {
        if v.page_index >= page_count {
            v.page_index = page_count - 1;
        }
    }
}

fn sync_back_active_pane(state: &mut AppState) {
    if let Some(active) = state.doc_views.get_mut(state.active_view_idx) {
        active.page_index = state.active_page;
        active.zoom = state.zoom;
        active.pan_offset = state.pan_offset;
        active.layout_mode = state.doc_layout_mode;
        active.grid_cols = state.doc_grid_cols;
    }
}

fn show_document_view_bar(ui: &mut egui::Ui, state: &mut AppState, accent: egui::Color32) {
    let panel_bg = to_color32(&state.theme.active.colors.panel_bg);
    let border = to_color32(&state.theme.active.colors.border);
    egui::Frame::NONE
        .fill(panel_bg)
        .stroke(egui::Stroke::new(1.0, border))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Layout:").small().weak());
                for (mode, ic, tip) in [
                    (PageLayoutMode::Single, IconKind::LayoutSingle, "Single page view"),
                    (PageLayoutMode::Vertical, IconKind::LayoutVertical, "Downwards continuous column"),
                    (PageLayoutMode::Horizontal, IconKind::LayoutHorizontal, "Sideways horizontal strip"),
                    (
                        PageLayoutMode::Grid,
                        IconKind::LayoutGrid,
                        "Multi-page grid layout (Right-click for columns, tiling order & gap)",
                    ),
                ] {
                    let resp = small_icon_button(ui, ic, "", state.doc_layout_mode == mode, accent, tip);
                    if resp.clicked() {
                        state.doc_layout_mode = mode;
                    }
                    if mode == PageLayoutMode::Grid {
                        resp.context_menu(|ui| {
                            ui.strong("Grid Layout Options");
                            ui.horizontal(|ui| {
                                ui.label("Columns:");
                                let mut cols = state.doc_grid_cols.clamp(1, 10);
                                if ui.add(egui::DragValue::new(&mut cols).range(1..=10)).changed() {
                                    state.doc_grid_cols = cols;
                                    state.doc_layout_mode = PageLayoutMode::Grid;
                                }
                                for c in [2usize, 3, 4] {
                                    if ui.selectable_label(state.doc_grid_cols == c, format!("{c}")).clicked() {
                                        state.doc_grid_cols = c;
                                        state.doc_layout_mode = PageLayoutMode::Grid;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Tile Order:");
                                ui.selectable_value(
                                    &mut state.doc_grid_order,
                                    GridTileOrder::RowMajor,
                                    "Rows (Left-Right)",
                                );
                                ui.selectable_value(
                                    &mut state.doc_grid_order,
                                    GridTileOrder::ColMajor,
                                    "Cols (Top-Bottom)",
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label("Gap:");
                                ui.add(
                                    egui::DragValue::new(&mut state.doc_grid_gap_px)
                                        .speed(0.5)
                                        .range(4.0..=64.0)
                                        .suffix(" px"),
                                );
                            });
                        });
                    }
                }
                if state.doc_layout_mode == PageLayoutMode::Grid {
                    let mut cols = state.doc_grid_cols.clamp(1, 10);
                    ui.label(egui::RichText::new("Cols:").small());
                    if ui.add(egui::DragValue::new(&mut cols).range(1..=10)).changed() {
                        state.doc_grid_cols = cols;
                    }
                }

                ui.separator();
                let has_doc = state.handle.is_some();
                ui.add_enabled_ui(has_doc && !state.ocr_in_progress, |ui| {
                    let ocr_lbl = if state.ocr_in_progress {
                        "OCR..."
                    } else {
                        "OCR"
                    };
                    ui.menu_button(ocr_lbl, |ui| {
                        ui.strong("OCR Mode");
                        if ui
                            .button("Approximate Font")
                            .on_hover_text("Match detected text to the closest installed or document font and ink appearance")
                            .clicked()
                        {
                            state.start_ocr_scan_with_mode(
                                vec![state.active_page],
                                None,
                                OcrMode::ApproximateFont,
                            );
                            ui.close();
                        }
                        if ui
                            .button("Generate Vector Font")
                            .on_hover_text("Build a custom .ttf font from vector outlines or scanned letter shapes")
                            .clicked()
                        {
                            state.start_ocr_scan_with_mode(
                                vec![state.active_page],
                                None,
                                OcrMode::GenerateVectorFont,
                            );
                            ui.close();
                        }
                        if ui
                            .button("Cropped Scan Glyphs")
                            .on_hover_text("Lift text onto cloned paper background and reuse cropped scan letters for edits")
                            .clicked()
                        {
                            state.start_ocr_scan_with_mode(
                                vec![state.active_page],
                                None,
                                OcrMode::CroppedGlyphAtlas,
                            );
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button("Region Text Capture")
                            .on_hover_text("Drag a box over any area to select and copy text without modifying the PDF")
                            .clicked()
                        {
                            state.active_tool = ActiveTool::BoxOcr;
                            ui.close();
                        }
                    });
                });
                if small_icon_button(
                    ui,
                    IconKind::BoxOcr,
                    "Box OCR",
                    state.active_tool == ActiveTool::BoxOcr,
                    accent,
                    "Drag a box to recognize text non-destructively, then box-select or click words to copy",
                )
                .clicked()
                {
                    state.active_tool = if state.active_tool == ActiveTool::BoxOcr {
                        ActiveTool::Select
                    } else {
                        ActiveTool::BoxOcr
                    };
                }

                ui.separator();
                ui.label(egui::RichText::new("Views:").small().weak());
                for (split, ic, tip) in [
                    (MultiViewSplit::Single, IconKind::LayoutSingle, "1 Document View"),
                    (MultiViewSplit::SideBySide, IconKind::SplitHorizontal, "2 Views Side-by-Side"),
                    (MultiViewSplit::TopBottom, IconKind::SplitVertical, "2 Views Top & Bottom"),
                    (MultiViewSplit::Quad, IconKind::SplitGrid, "4 Simultaneous Views"),
                ] {
                    if small_icon_button(ui, ic, "", state.multi_view_split == split, accent, tip)
                        .clicked()
                    {
                        state.multi_view_split = split;
                        sync_document_views(state);
                    }
                }
                ui.separator();
                let pg_count = state.page_count().max(1);
                ui.label(
                    egui::RichText::new(format!(
                        "Active View #{} · Page {}/{} · {:.0}%",
                        state.active_view_idx + 1,
                        state.active_page + 1,
                        pg_count,
                        state.zoom * 100.0
                    ))
                    .small()
                    .weak(),
                );

                ui.separator();
                if small_icon_button(
                    ui,
                    IconKind::Ruler,
                    "Rulers",
                    state.show_rulers,
                    accent,
                    "Toggle document edge rulers on all 4 sides",
                )
                .clicked()
                {
                    state.show_rulers = !state.show_rulers;
                    state.save_display_prefs();
                }
                egui::ComboBox::from_id_salt("canvas_ruler_unit_combo")
                    .selected_text(state.ruler_unit.label())
                    .width(48.0)
                    .show_ui(ui, |ui| {
                        for u in RulerUnit::ALL {
                            if ui
                                .selectable_value(&mut state.ruler_unit, u, u.label())
                                .changed()
                            {
                                state.save_display_prefs();
                            }
                        }
                    });
                if small_icon_button(
                    ui,
                    IconKind::Ruler,
                    "Measure",
                    state.active_tool == ActiveTool::Measure,
                    accent,
                    "Measure distance between two points (M). Hold Shift for 45 deg snap.",
                )
                .clicked()
                {
                    if state.active_tool == ActiveTool::Measure {
                        state.active_tool = ActiveTool::Select;
                        state.measure_anchor_pt = None;
                        state.measure_current_pt = None;
                    } else {
                        state.active_tool = ActiveTool::Measure;
                    }
                }
                if (!state.measure_segments.is_empty() || state.measure_anchor_pt.is_some())
                    && ui.small_button("Clear Dist").clicked()
                {
                    state.measure_anchor_pt = None;
                    state.measure_current_pt = None;
                    state.measure_segments.clear();
                }
                if small_icon_button(
                    ui,
                    IconKind::RealScale,
                    "1:1 Real",
                    false,
                    accent,
                    "Match zoom to real-life physical screen size (1 cm on screen = 1 cm physical)",
                )
                .clicked()
                {
                    let rz = state.real_size_zoom(ui.ctx().pixels_per_point());
                    state.zoom = rz;
                    state.last_zoom_change_time = Some(std::time::Instant::now());
                    state.log(format!(
                        "Zoom set to 1:1 physical screen scale ({:.1}% @ {:.0} PPI)",
                        rz * 100.0,
                        state.monitor_physical_ppi
                    ));
                }
                if ui
                    .small_button("Cal")
                    .on_hover_text("Calibrate monitor physical PPI for exact 1:1 scale")
                    .clicked()
                {
                    state.show_calibrate_modal = true;
                }
                ui.separator();
                if ui
                    .add_enabled_ui(has_doc, |ui| {
                        small_icon_button(
                            ui,
                            IconKind::Present,
                            "Present",
                            false,
                            accent,
                            "Present from current page (Shift+F5) · F5 for Slide 1",
                        )
                    })
                    .inner
                    .clicked()
                {
                    state.start_presentation(true);
                }
            });
        });
}

fn render_split_pane(
    ui: &mut egui::Ui,
    state: &mut AppState,
    accent: egui::Color32,
    v_idx: usize,
    pane_rect: egui::Rect,
) {
    let is_active = v_idx == state.active_view_idx;
    let border_col = if is_active {
        accent
    } else {
        to_color32(&state.theme.active.colors.border)
    };
    let panel_bg = to_color32(&state.theme.active.colors.panel_bg);
    let page_count = state.page_count().max(1);

    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(pane_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child_ui.set_clip_rect(pane_rect);

    egui::Frame::NONE
        .stroke(egui::Stroke::new(if is_active { 1.5 } else { 1.0 }, border_col))
        .show(&mut child_ui, |ui| {
            // Compact per-view header bar (switch focus, page, zoom)
            egui::Frame::NONE
                .fill(panel_bg)
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let title = if is_active {
                            format!("View {} (Active)", v_idx + 1)
                        } else {
                            format!("View {}", v_idx + 1)
                        };
                        if ui.selectable_label(is_active, title).clicked() && !is_active {
                            switch_active_pane(state, v_idx);
                        }
                        if is_active {
                            if small_icon_button(ui, IconKind::ChevronLeft, "", false, accent, "Previous page")
                                .clicked()
                                && state.active_page > 0
                            {
                                state.set_active_page(state.active_page - 1);
                            }
                            ui.label(
                                egui::RichText::new(format!("P{}/{}", state.active_page + 1, page_count))
                                    .small(),
                            );
                            if small_icon_button(ui, IconKind::ChevronRight, "", false, accent, "Next page")
                                .clicked()
                                && state.active_page + 1 < page_count
                            {
                                state.set_active_page(state.active_page + 1);
                            }
                            let mut z = state.zoom * 100.0;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut z)
                                        .speed(2.0)
                                        .range(10.0..=800.0)
                                        .suffix("%"),
                                )
                                .changed()
                            {
                                state.zoom = z / 100.0;
                            }
                        } else if let Some(pane) = state.doc_views.get_mut(v_idx) {
                            if small_icon_button(ui, IconKind::ChevronLeft, "", false, accent, "Previous page")
                                .clicked()
                                && pane.page_index > 0
                            {
                                pane.page_index -= 1;
                            }
                            ui.label(
                                egui::RichText::new(format!("P{}/{}", pane.page_index + 1, page_count))
                                    .small(),
                            );
                            if small_icon_button(ui, IconKind::ChevronRight, "", false, accent, "Next page")
                                .clicked()
                                && pane.page_index + 1 < page_count
                            {
                                pane.page_index += 1;
                            }
                            let mut z = pane.zoom * 100.0;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut z)
                                        .speed(2.0)
                                        .range(10.0..=800.0)
                                        .suffix("%"),
                                )
                                .changed()
                            {
                                pane.zoom = z / 100.0;
                            }
                        }
                    });
                });

            if is_active {
                show_active_canvas_pane(ui, state, accent);
                sync_back_active_pane(state);
            } else {
                show_secondary_canvas_pane(ui, state, accent, v_idx);
            }
        });
}

fn switch_active_pane(state: &mut AppState, target_idx: usize) {
    sync_back_active_pane(state);
    if target_idx < state.doc_views.len() {
        state.active_view_idx = target_idx;
        let pane = state.doc_views[target_idx].clone();
        state.zoom = pane.zoom;
        state.pan_offset = pane.pan_offset;
        state.set_active_page(pane.page_index);
    }
}

fn fit_rect_aspect(container: egui::Rect, w: f32, h: f32) -> egui::Rect {
    if w <= 0.0 || h <= 0.0 || container.width() <= 0.0 || container.height() <= 0.0 {
        return container;
    }
    let scale = (container.width() / w).min(container.height() / h);
    egui::Rect::from_center_size(container.center(), egui::vec2(w * scale, h * scale))
}

fn show_secondary_canvas_pane(
    ui: &mut egui::Ui,
    state: &mut AppState,
    accent: egui::Color32,
    v_idx: usize,
) {
    let outer_avail = ui.available_rect_before_wrap();
    let ruler_thickness =
        if state.show_rulers && outer_avail.width() > 80.0 && outer_avail.height() > 80.0 {
            22.0_f32
        } else {
            0.0
        };
    let avail = outer_avail.shrink(ruler_thickness);
    let resp = ui.allocate_rect(outer_avail, egui::Sense::click_and_drag());
    let Some(mut pane) = state.doc_views.get(v_idx).cloned() else {
        return;
    };

    let (ctrl_down, smooth_scroll, raw_wheel_y, pointer_pos) = ui.ctx().input(|i| {
        let wy: f32 = i
            .raw
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                _ => None,
            })
            .sum();
        (
            i.modifiers.ctrl || i.modifiers.command,
            i.smooth_scroll_delta,
            wy,
            i.pointer.hover_pos(),
        )
    });

    if pointer_pos.is_some_and(|p| avail.contains(p)) {
        let wy = if raw_wheel_y.abs() > 0.05 {
            raw_wheel_y * 20.0
        } else {
            smooth_scroll.y
        };
        if ctrl_down && wy.abs() > 0.05 {
            let factor = (1.0 + wy * state.theme.active.zoom.wheel_sensitivity).clamp(0.5, 2.0);
            pane.zoom = (pane.zoom * factor).clamp(
                state.theme.active.zoom.min_zoom,
                state.theme.active.zoom.max_zoom,
            );
        } else if smooth_scroll.x.abs() > 0.1 || smooth_scroll.y.abs() > 0.1 {
            pane.pan_offset += smooth_scroll;
        }
    }
    if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged() {
        pane.pan_offset += resp.drag_delta();
    }

    let (pw_pt, ph_pt) = state
        .rendered_page_dimensions
        .get(&pane.page_index)
        .copied()
        .or_else(|| {
            state
                .handle
                .as_ref()
                .and_then(|h| h.doc())
                .and_then(|d| page_dimensions_pt(d, pane.page_index).ok())
        })
        .unwrap_or((612.0, 792.0));

    let px_per_pt = (pane.zoom * 96.0 / 72.0) as f64;
    let page_rect = egui::Rect::from_center_size(
        avail.center() + pane.pan_offset,
        egui::vec2((pw_pt * px_per_pt) as f32, (ph_pt * px_per_pt) as f32),
    );
    let zoom_pct = (pane.zoom * 100.0).round().max(10.0) as u32;
    let tex_key = (state.doc_revision, pane.page_index, zoom_pct);
    let tex = state.textures.get(&tex_key).cloned();
    if tex.is_none() {
        if let Some(bytes) = &state.cached_pdf_bytes {
            state.render_worker.submit(pede_ef_render::RenderJob {
                key: TileCacheKey {
                    doc_revision: state.doc_revision,
                    page_index: pane.page_index,
                    zoom_pct,
                    tile_rect: None,
                },
                is_thumbnail: false,
                pdf_bytes: std::sync::Arc::clone(bytes),
                zoom: pane.zoom,
            });
        }
    }

    let painter = ui.painter_at(avail);
    painter.rect_filled(page_rect, 0.0, egui::Color32::WHITE);
    if let Some(t) = tex {
        let r = fit_rect_aspect(page_rect, t.resolution_vec2().x, t.resolution_vec2().y);
        painter.image(
            t.id(),
            r,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else if let Some(thumb) = state.thumb_textures.get(&(state.doc_revision, pane.page_index)) {
        let r = fit_rect_aspect(
            page_rect,
            thumb.resolution_vec2().x,
            thumb.resolution_vec2().y,
        );
        painter.image(
            thumb.id(),
            r,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        painter.text(
            page_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("Rendering Page {}...", pane.page_index + 1),
            egui::FontId::proportional(13.0),
            egui::Color32::DARK_GRAY,
        );
    }
    painter.rect_stroke(
        page_rect,
        0.0,
        egui::Stroke::new(1.0, accent.linear_multiply(0.45)),
        egui::StrokeKind::Outside,
    );

    if ruler_thickness > 0.0 {
        draw_four_edge_rulers(
            ui,
            state,
            outer_avail,
            ruler_thickness,
            page_rect,
            pw_pt,
            ph_pt,
            px_per_pt,
            pointer_pos.filter(|p| outer_avail.contains(*p)),
            accent,
        );
    }

    if let Some(drag_pg) = state.dragging_page_idx
        && pointer_pos.is_some_and(|p| outer_avail.contains(p))
    {
        draw_drop_overlay(
            ui,
            avail.shrink(6.0),
            accent,
            &format!("Drop Page {} into View {}", drag_pg + 1, v_idx + 1),
            "Release to display this page in this view",
        );
        if ui.input(|i| i.pointer.any_released()) {
            let clamped = drag_pg.min(state.page_count().saturating_sub(1));
            pane.page_index = clamped;
            state.dragging_page_idx = None;
            state.doc_views[v_idx] = pane;
            switch_active_pane(state, v_idx);
            return;
        }
    }

    state.doc_views[v_idx] = pane;
    if resp.clicked() || resp.double_clicked() {
        switch_active_pane(state, v_idx);
    }
}

fn show_active_canvas_pane(ui: &mut egui::Ui, state: &mut AppState, accent: egui::Color32) {
        let outer_avail = ui.available_rect_before_wrap();
        let ruler_thickness = if state.show_rulers && outer_avail.width() > 80.0 && outer_avail.height() > 80.0 {
            22.0_f32
        } else {
            0.0
        };
        let avail = outer_avail.shrink(ruler_thickness);
        let response = ui.allocate_rect(outer_avail, egui::Sense::click_and_drag());

        let (
            zoom_delta,
            ctrl_down,
            shift_down,
            smooth_scroll,
            raw_wheel_y,
            pointer_pos,
            press_origin,
            latest_pos,
            any_released,
        ) = ui.ctx().input(|i| {
            let wheel_y: f32 = i
                .raw
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                    _ => None,
                })
                .sum();
            (
                i.zoom_delta(),
                i.modifiers.ctrl || i.modifiers.command,
                i.modifiers.shift,
                i.smooth_scroll_delta,
                wheel_y,
                i.pointer.hover_pos(),
                i.pointer.press_origin(),
                i.pointer.latest_pos(),
                i.pointer.any_released(),
            )
        });

        let pointer_in_canvas = pointer_pos.is_some_and(|p| avail.contains(p));
        if pointer_in_canvas {
            let zcfg = &state.theme.active.zoom;
            let wheel_y = if raw_wheel_y.abs() > 0.05 {
                raw_wheel_y * 20.0
            } else {
                smooth_scroll.y
            };
            let factor: f32 = if (zoom_delta - 1.0).abs() > 0.001 {
                zoom_delta
            } else if ctrl_down && wheel_y.abs() > 0.05 {
                (1.0_f32 + wheel_y * zcfg.wheel_sensitivity).clamp(0.5, 2.0)
            } else {
                1.0
            };

            if (factor - 1.0).abs() > 0.001 {
                let new_zoom = (state.zoom * factor).clamp(zcfg.min_zoom, zcfg.max_zoom);
                if (new_zoom - state.zoom).abs() > 1e-4 {
                    let anchor = pointer_pos.unwrap_or_else(|| avail.center());
                    let old_center = avail.center() + state.pan_offset;
                    let rel = anchor - old_center;
                    let ratio = new_zoom / state.zoom;
                    let new_center = anchor - rel * ratio;
                    state.pan_offset = new_center - avail.center();
                    state.zoom = new_zoom;
                    state.last_zoom_change_time = Some(std::time::Instant::now());
                }
            } else if !ctrl_down && (smooth_scroll.x.abs() > 0.1 || smooth_scroll.y.abs() > 0.1) {
                if shift_down {
                    state.pan_offset.x += smooth_scroll.y + smooth_scroll.x;
                } else {
                    state.pan_offset += smooth_scroll;
                }
            }
        }

        if response.dragged_by(egui::PointerButton::Middle)
            || (state.active_tool == ActiveTool::Pan && response.dragged())
        {
            state.pan_offset += response.drag_delta();
        }

        let (pw_pt, ph_pt) = if state.visual_layout.width_pt > 1.0 && state.visual_layout.height_pt > 1.0 {
            (state.visual_layout.width_pt, state.visual_layout.height_pt)
        } else if let Some(&dims) = state.rendered_page_dimensions.get(&state.active_page) {
            dims
        } else {
            state
                .handle
                .as_ref()
                .and_then(|h| h.doc())
                .and_then(|doc| page_dimensions_pt(doc, state.active_page).ok())
                .unwrap_or((612.0, 792.0))
        };

        let px_per_pt = (state.zoom * 96.0 / 72.0) as f64;
        let page_w_px = (pw_pt * px_per_pt) as f32;
        let page_h_px = (ph_pt * px_per_pt) as f32;
        let zoom_pct = (state.zoom * 100.0).round().max(10.0) as u32;

        let page_center = avail.center() + state.pan_offset;
        let page_rect =
            egui::Rect::from_center_size(page_center, egui::vec2(page_w_px, page_h_px));

        let tex_key = (state.doc_revision, state.active_page, zoom_pct);
        let exact_tex = state.textures.get(&tex_key).cloned();
        if exact_tex.is_none() {
            let zoom_settled = state
                .last_zoom_change_time
                .map_or(true, |t| t.elapsed().as_millis() >= 75);
            let has_fallback_tex = state
                .last_page_texture
                .as_ref()
                .is_some_and(|(p, _)| *p == state.active_page);
            if zoom_settled || !has_fallback_tex {
                if zoom_settled {
                    state.last_zoom_change_time = None;
                }
                if let Some(bytes) = &state.cached_pdf_bytes {
                    state.render_worker.submit(pede_ef_render::RenderJob {
                        key: TileCacheKey {
                            doc_revision: state.doc_revision,
                            page_index: state.active_page,
                            zoom_pct,
                            tile_rect: None,
                        },
                        is_thumbnail: false,
                        pdf_bytes: std::sync::Arc::clone(bytes),
                        zoom: state.zoom,
                    });
                }
            }
        } else {
            state.last_zoom_change_time = None;
        }

        let painter = ui.painter_at(avail);
        let mut extra_page_hit_rects: Vec<(usize, egui::Rect, f64, f64)> = Vec::new();
        if state.doc_layout_mode != PageLayoutMode::Single {
            extra_page_hit_rects = paint_layout_sibling_pages(
                state,
                &painter,
                avail,
                page_rect,
                pw_pt,
                ph_pt,
                px_per_pt,
                zoom_pct,
                accent,
            );
        }

        painter.rect_filled(page_rect, 0.0, egui::Color32::WHITE);
        if let Some(tex) = exact_tex {
            painter.image(
                tex.id(),
                page_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else if let Some((p, fallback_tex)) = &state.last_page_texture {
            if *p == state.active_page {
                painter.image(
                    fallback_tex.id(),
                    page_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                painter.text(
                    page_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Rendering page...",
                    egui::FontId::proportional(14.0),
                    egui::Color32::DARK_GRAY,
                );
            }
        } else {
            painter.text(
                page_rect.center(),
                egui::Align2::CENTER_CENTER,
                "Rendering page...",
                egui::FontId::proportional(14.0),
                egui::Color32::DARK_GRAY,
            );
        }
        painter.rect_stroke(
            page_rect,
            0.0,
            egui::Stroke::new(1.0, to_color32(&state.theme.active.colors.border_strong)),
            egui::StrokeKind::Outside,
        );

        let pdf_to_screen = |bx: f64, by: f64, bw: f64, bh: f64| -> egui::Rect {
            let x0 = page_rect.min.x + (bx * px_per_pt) as f32;
            let x1 = page_rect.min.x + ((bx + bw) * px_per_pt) as f32;
            let y0 = page_rect.min.y + ((ph_pt - (by + bh)) * px_per_pt) as f32;
            let y1 = page_rect.min.y + ((ph_pt - by) * px_per_pt) as f32;
            egui::Rect::from_min_max(
                egui::pos2(x0.min(x1), y0.min(y1)),
                egui::pos2(x0.max(x1), y0.max(y1)),
            )
        };
        let screen_to_pdf = |pos: egui::Pos2| -> (f64, f64) {
            let pdf_x = ((pos.x - page_rect.min.x) as f64) / px_per_pt;
            let pdf_y = ph_pt - (((pos.y - page_rect.min.y) as f64) / px_per_pt);
            (pdf_x, pdf_y)
        };

        let sel_stroke = to_color32(&state.theme.active.colors.selection_stroke);
        let sel_fill = to_color32(&state.theme.active.colors.selection_fill);

        // Hover highlight & cursor hints for resize/rotate handles
        let union_bounds_pt = state.selection_union_bounds_pt();
        let union_screen_rect =
            union_bounds_pt.map(|[ux, uy, uw, uh]| pdf_to_screen(ux, uy, uw, uh));

        if state.active_tool == ActiveTool::Select {
            if let (Some(sr), Some(pos)) = (union_screen_rect, pointer_pos) {
                if let Some(hk) = hit_test_transform_handle(sr, pos) {
                    let cursor = match hk {
                        TransformHandleKind::Top | TransformHandleKind::Bottom => {
                            egui::CursorIcon::ResizeVertical
                        }
                        TransformHandleKind::Left | TransformHandleKind::Right => {
                            egui::CursorIcon::ResizeHorizontal
                        }
                        TransformHandleKind::TopLeft | TransformHandleKind::BottomRight => {
                            egui::CursorIcon::ResizeNwSe
                        }
                        TransformHandleKind::TopRight | TransformHandleKind::BottomLeft => {
                            egui::CursorIcon::ResizeNeSw
                        }
                        TransformHandleKind::Rotate => egui::CursorIcon::Grab,
                    };
                    ui.ctx().set_cursor_icon(cursor);
                }
            }
        }

        let hovered_obj_idx = if response.hovered() {
            pointer_pos
                .filter(|p| page_rect.contains(*p))
                .and_then(|pos| {
                    hit_test_visual_object(state, pw_pt, ph_pt, pos, &pdf_to_screen)
                        .map(|o| o.object_index)
                })
        } else {
            None
        };

        for obj in &state.visual_layout.objects {
            let r = pdf_to_screen(obj.x_pt, obj.y_pt, obj.width_pt, obj.height_pt);
            let is_sel = state.selected_visual_objects.contains(&obj.object_index)
                || state.selected_visual_object_index == Some(obj.object_index);
            let is_hov = hovered_obj_idx == Some(obj.object_index);

            let tool_shows_hint = match state.active_tool {
                ActiveTool::EditText => obj.kind == VisualObjectKind::Text,
                ActiveTool::PlaceImage => obj.kind == VisualObjectKind::Image,
                ActiveTool::SelectVector => obj.kind == VisualObjectKind::Path,
                ActiveTool::Select => is_hov || is_sel,
                _ => is_sel,
            };

            if is_sel {
                painter.rect_filled(r, 0.0, sel_fill);
                painter.rect_stroke(
                    r,
                    0.0,
                    egui::Stroke::new(1.5, sel_stroke),
                    egui::StrokeKind::Outside,
                );
                if state.drag_start_pdf.is_some() {
                    let (dx_pt, dy_pt) = state.drag_delta_pt;
                    let ghost = pdf_to_screen(
                        obj.x_pt + dx_pt,
                        obj.y_pt + dy_pt,
                        obj.width_pt,
                        obj.height_pt,
                    );
                    painter.rect_stroke(
                        ghost,
                        0.0,
                        egui::Stroke::new(1.4, egui::Color32::from_rgb(56, 189, 248)),
                        egui::StrokeKind::Outside,
                    );
                }
            } else if is_hov {
                let hover_col = match obj.kind {
                    VisualObjectKind::Text => sel_stroke,
                    VisualObjectKind::Image => egui::Color32::from_rgb(16, 185, 129),
                    VisualObjectKind::Path => egui::Color32::from_rgb(96, 165, 250),
                    VisualObjectKind::Form => egui::Color32::from_rgb(168, 85, 247),
                };
                painter.rect_stroke(
                    r,
                    0.0,
                    egui::Stroke::new(1.2, hover_col),
                    egui::StrokeKind::Outside,
                );
            } else if tool_shows_hint {
                let hint_col = match obj.kind {
                    VisualObjectKind::Text => sel_stroke.linear_multiply(0.55),
                    VisualObjectKind::Image => egui::Color32::from_rgb(16, 185, 129),
                    VisualObjectKind::Path => egui::Color32::from_rgb(96, 165, 250),
                    VisualObjectKind::Form => egui::Color32::from_rgb(168, 85, 247),
                };
                painter.rect_stroke(
                    r,
                    0.0,
                    egui::Stroke::new(0.8, hint_col),
                    egui::StrokeKind::Inside,
                );
            }
        }

        // Figma selection bounding frame + 8 resize handles + outer-corner rotation hint
        if let Some(sr) = union_screen_rect {
            if state.selected_visual_objects.len() > 1 {
                painter.rect_stroke(
                    sr,
                    0.0,
                    egui::Stroke::new(1.5, accent),
                    egui::StrokeKind::Outside,
                );
            }
            for (_, h_rect) in selection_handle_rects(sr) {
                painter.rect_filled(h_rect, 1.0, egui::Color32::WHITE);
                painter.rect_stroke(
                    h_rect,
                    1.0,
                    egui::Stroke::new(1.3, sel_stroke),
                    egui::StrokeKind::Inside,
                );
            }
        }

        // Cross-page selection outlines on visible sibling pages
        if !extra_page_hit_rects.is_empty() && !state.multi_page_selection.is_empty() {
            let sibling_sel: Vec<(usize, egui::Rect, f64, BTreeSet<usize>)> = extra_page_hit_rects
                .iter()
                .filter_map(|&(pg, pr, _, ph)| {
                    state
                        .multi_page_selection
                        .get(&pg)
                        .filter(|s| !s.is_empty())
                        .map(|s| (pg, pr, ph, s.clone()))
                })
                .collect();
            for (pg, pr, ph, sel_set) in sibling_sel {
                if let Some(layout) = state.get_or_inspect_page_visual(pg) {
                    for vo in &layout.objects {
                        if sel_set.contains(&vo.object_index) {
                            let r = page_pdf_to_screen(pr, ph, px_per_pt, vo.x_pt, vo.y_pt, vo.width_pt, vo.height_pt);
                            painter.rect_filled(r, 0.0, sel_fill);
                            painter.rect_stroke(r, 0.0, egui::Stroke::new(1.5, sel_stroke), egui::StrokeKind::Outside);
                        }
                    }
                }
            }
            let pages_with_sel = state.multi_page_selection.values().filter(|s| !s.is_empty()).count();
            if pages_with_sel > 1 {
                let badge = egui::Rect::from_min_size(
                    avail.left_top() + egui::vec2(10.0, 10.0),
                    egui::vec2(210.0, 22.0),
                );
                painter.rect_filled(badge, 4.0, to_color32(&state.theme.active.colors.panel_bg));
                painter.rect_stroke(badge, 4.0, egui::Stroke::new(1.0, accent), egui::StrokeKind::Inside);
                painter.text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{} obj across {} pages", state.total_selected_count(), pages_with_sel),
                    egui::FontId::monospace(10.5),
                    accent,
                );
            }
        }

        // Link overlays
        for (i, lk) in state.page_links.iter().enumerate() {
            let [x0, y0, x1, y1] = lk.rect;
            let r = pdf_to_screen(x0, y0, (x1 - x0).abs(), (y1 - y0).abs());
            let is_sel = state.selected_link_idx == Some(i);
            if is_sel || state.active_tool == ActiveTool::EditLink {
                painter.rect_stroke(
                    r,
                    0.0,
                    egui::Stroke::new(
                        if is_sel { 2.0 } else { 1.0 },
                        egui::Color32::from_rgb(245, 158, 11),
                    ),
                    egui::StrokeKind::Inside,
                );
            }
        }

        // Live preview for handle drag (resize or Figma-style rotate)
        if let Some(hd) = &state.handle_drag {
            let preview_col = egui::Color32::from_rgb(56, 189, 248);
            match hd.kind {
                TransformHandleKind::Rotate => {
                    let [ox, oy, ow, oh] = hd.orig_bounds;
                    let deg = compute_drag_rotation_deg(hd, shift_down);
                    let or_screen = pdf_to_screen(ox, oy, ow, oh);
                    let c = or_screen.center();
                    let rad = (deg as f32).to_radians();
                    let rot_pt = |p: egui::Pos2| {
                        let d = p - c;
                        egui::pos2(
                            c.x + d.x * rad.cos() - d.y * rad.sin(),
                            c.y + d.x * rad.sin() + d.y * rad.cos(),
                        )
                    };
                    let corners = [
                        rot_pt(or_screen.left_top()),
                        rot_pt(or_screen.right_top()),
                        rot_pt(or_screen.right_bottom()),
                        rot_pt(or_screen.left_bottom()),
                        rot_pt(or_screen.left_top()),
                    ];
                    painter.line(corners.to_vec(), egui::Stroke::new(1.6, preview_col));
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        format!("{:.1}°", deg),
                        egui::FontId::monospace(12.0),
                        preview_col,
                    );
                }
                _ => {
                    let [nx, ny, nw, nh] =
                        compute_resized_bounds(hd, shift_down || state.aspect_lock);
                    let pr = pdf_to_screen(nx, ny, nw, nh);
                    painter.rect_stroke(
                        pr,
                        0.0,
                        egui::Stroke::new(1.6, preview_col),
                        egui::StrokeKind::Outside,
                    );
                    painter.text(
                        pr.center_bottom() + egui::vec2(0.0, 12.0),
                        egui::Align2::CENTER_CENTER,
                        format!("{nw:.1} × {nh:.1} pt"),
                        egui::FontId::monospace(11.0),
                        preview_col,
                    );
                }
            }
        }

        if state.active_tool == ActiveTool::Measure {
            if let (Some(a), Some(pos)) = (state.measure_anchor_pt, pointer_pos) {
                let raw = screen_to_pdf(pos);
                state.measure_current_pt = Some(if shift_down {
                    snap_measure_angle(a, raw)
                } else {
                    raw
                });
            }
        }

        // Box OCR live drag rectangle & word-selection marquee preview
        if let Some((sx, sy)) = state.box_ocr_select_start_pt
            && let Some((cx, cy)) = state.box_ocr_select_curr_pt
        {
            let bx = sx.min(cx);
            let by = sy.min(cy);
            let bw = (cx - sx).abs().max(1.0);
            let bh = (cy - sy).abs().max(1.0);
            let sr = pdf_to_screen(bx, by, bw, bh);
            painter.rect_filled(sr, 2.0, accent.linear_multiply(0.22));
            painter.rect_stroke(
                sr,
                2.0,
                egui::Stroke::new(1.5, accent),
                egui::StrokeKind::Inside,
            );
        } else if matches!(
            state.active_tool,
            ActiveTool::BoxOcr
                | ActiveTool::BoxCodeScan
                | ActiveTool::BoxTableExtract
                | ActiveTool::BoxFormulaExtract
        ) {
            if let (Some((t_pg, sx, sy)), Some((_, cx, cy))) =
                (state.box_region_drag_start_pt, state.box_region_drag_curr_pt)
            {
                let target_geom = if t_pg == state.active_page {
                    Some((page_rect, ph_pt))
                } else {
                    extra_page_hit_rects
                        .iter()
                        .find(|(p, _, _, _)| *p == t_pg)
                        .map(|&(_, r, _, ph)| (r, ph))
                };
                if let Some((pr, ph)) = target_geom {
                    let bx = sx.min(cx);
                    let by = sy.min(cy);
                    let bw = (cx - sx).abs().max(2.0);
                    let bh = (cy - sy).abs().max(2.0);
                    let sr = page_pdf_to_screen(pr, ph, px_per_pt, bx, by, bw, bh);
                    let box_col = match state.active_tool {
                        ActiveTool::BoxCodeScan => egui::Color32::from_rgb(34, 197, 94),
                        ActiveTool::BoxTableExtract => egui::Color32::from_rgb(245, 158, 11),
                        ActiveTool::BoxFormulaExtract => egui::Color32::from_rgb(168, 85, 247),
                        _ => accent,
                    };
                    painter.rect_filled(sr, 2.0, box_col.linear_multiply(0.16));
                    painter.rect_stroke(
                        sr,
                        2.0,
                        egui::Stroke::new(1.8, box_col),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        sr.left_top() - egui::vec2(0.0, 11.0),
                        egui::Align2::LEFT_CENTER,
                        state.active_tool.label(),
                        egui::FontId::monospace(10.0),
                        box_col,
                    );
                }
            }
        }

        // Shape draw live preview
        if state.active_tool == ActiveTool::AddShape {
            if let (Some((sx, sy)), Some((cx, cy))) =
                (state.shape_draw_start_pdf, state.shape_draw_curr_pdf)
            {
                let bx = sx.min(cx);
                let by = sy.min(cy);
                let bw = (cx - sx).abs().max(1.0);
                let bh = (cy - sy).abs().max(1.0);
                let sr = pdf_to_screen(bx, by, bw, bh);
                let sc = egui::Color32::from_rgba_unmultiplied(
                    state.shape_stroke_rgba[0],
                    state.shape_stroke_rgba[1],
                    state.shape_stroke_rgba[2],
                    state.shape_stroke_rgba[3],
                );
                let fc = egui::Color32::from_rgba_unmultiplied(
                    state.shape_fill_rgba[0],
                    state.shape_fill_rgba[1],
                    state.shape_fill_rgba[2],
                    110,
                );
                match state.active_shape_kind {
                    ShapeKind::Rect => {
                        if state.shape_fill_enabled {
                            painter.rect_filled(sr, 0.0, fc);
                        }
                        if state.shape_stroke_enabled {
                            painter.rect_stroke(sr, 0.0, egui::Stroke::new(state.shape_stroke_width, sc), egui::StrokeKind::Inside);
                        }
                    }
                    ShapeKind::RoundedRect => {
                        let rad = (state.shape_corner_radius * px_per_pt as f32).min(sr.width().min(sr.height()) * 0.5);
                        if state.shape_fill_enabled {
                            painter.rect_filled(sr, rad, fc);
                        }
                        if state.shape_stroke_enabled {
                            painter.rect_stroke(sr, rad, egui::Stroke::new(state.shape_stroke_width, sc), egui::StrokeKind::Inside);
                        }
                    }
                    ShapeKind::Ellipse => {
                        if state.shape_fill_enabled {
                            painter.circle_filled(sr.center(), sr.width().min(sr.height()) * 0.5, fc);
                        }
                        if state.shape_stroke_enabled {
                            painter.circle_stroke(sr.center(), sr.width().min(sr.height()) * 0.5, egui::Stroke::new(state.shape_stroke_width, sc));
                        }
                    }
                    ShapeKind::Triangle | ShapeKind::Diamond | ShapeKind::Pentagon | ShapeKind::Hexagon | ShapeKind::Star => {
                        let poly = preview_polygon_pts(sr, state.active_shape_kind);
                        let stroke = if state.shape_stroke_enabled {
                            egui::Stroke::new(state.shape_stroke_width, sc)
                        } else {
                            egui::Stroke::NONE
                        };
                        painter.add(egui::Shape::convex_polygon(
                            poly.clone(),
                            if state.shape_fill_enabled && state.active_shape_kind != ShapeKind::Star {
                                fc
                            } else {
                                egui::Color32::TRANSPARENT
                            },
                            egui::Stroke::NONE,
                        ));
                        let mut closed = poly;
                        if let Some(first) = closed.first().copied() {
                            closed.push(first);
                        }
                        if state.shape_stroke_enabled || state.active_shape_kind == ShapeKind::Star {
                            painter.line(closed, stroke);
                        }
                    }
                    ShapeKind::Line | ShapeKind::Arrow | ShapeKind::DoubleArrow => {
                        let p0 = pdf_to_screen(sx, sy, 0.0, 0.0).center();
                        let p1 = pdf_to_screen(cx, cy, 0.0, 0.0).center();
                        painter.line_segment([p0, p1], egui::Stroke::new(state.shape_stroke_width.max(1.5), sc));
                    }
                }
            }
        }

        // Marquee Box & Lasso preview overlays + live match count badge
        if let (Some(ms), Some(mc)) = (state.marquee_start_screen, state.marquee_curr_screen) {
            let mr = egui::Rect::from_two_pos(ms, mc);
            painter.rect_filled(mr, 0.0, accent.linear_multiply(0.14));
            painter.rect_stroke(mr, 0.0, egui::Stroke::new(1.3, accent), egui::StrokeKind::Inside);
            let live_count = state
                .visual_layout
                .objects
                .iter()
                .filter(|o| !is_page_background_obj(o, pw_pt, ph_pt))
                .filter(|o| mr.intersects(pdf_to_screen(o.x_pt, o.y_pt, o.width_pt, o.height_pt)))
                .count();
            painter.text(
                mr.right_bottom() + egui::vec2(-4.0, 12.0),
                egui::Align2::RIGHT_CENTER,
                format!("{live_count} obj"),
                egui::FontId::monospace(10.5),
                accent,
            );
        }
        if state.lasso_points_screen.len() >= 2 {
            let mut pts = state.lasso_points_screen.clone();
            if let Some(first) = pts.first().copied() {
                pts.push(first);
            }
            painter.line(pts, egui::Stroke::new(1.6, accent));
            if let Some(last) = state.lasso_points_screen.last().copied() {
                let live_count = if state.lasso_points_screen.len() >= 3 {
                    state
                        .visual_layout
                        .objects
                        .iter()
                        .filter(|o| !is_page_background_obj(o, pw_pt, ph_pt))
                        .filter(|o| {
                            object_hits_lasso(
                                pdf_to_screen(o.x_pt, o.y_pt, o.width_pt, o.height_pt),
                                &state.lasso_points_screen,
                            )
                        })
                        .count()
                } else {
                    0
                };
                painter.text(
                    last + egui::vec2(10.0, 10.0),
                    egui::Align2::LEFT_CENTER,
                    format!("Lasso ({live_count})"),
                    egui::FontId::monospace(10.5),
                    accent,
                );
            }
        }

        let box_ocr_crop_rect = state
            .box_ocr_result
            .as_ref()
            .filter(|r| r.page_index == state.active_page)
            .map(|r| pdf_to_screen(r.box_rect_pt[0], r.box_rect_pt[1], r.box_rect_pt[2], r.box_rect_pt[3]));

        // Primary drag interaction: Box OCR word selection -> Handles -> Marquee/Lasso -> Shape Draw
        let alt_down = ui.ctx().input(|i| i.modifiers.alt);
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos().or(latest_pos) {
                let start_pos = press_origin.filter(|p| avail.contains(*p)).unwrap_or(pos);
                let curr_pos = latest_pos.unwrap_or(pos);
                if box_ocr_crop_rect.is_some_and(|cr| cr.contains(start_pos)) {
                    state.box_ocr_select_start_pt = Some(screen_to_pdf(start_pos));
                    state.box_ocr_select_curr_pt = Some(screen_to_pdf(curr_pos));
                } else if matches!(
                    state.active_tool,
                    ActiveTool::Select | ActiveTool::EditText | ActiveTool::SelectVector
                ) {
                    if state.active_tool == ActiveTool::Select {
                        if let (Some(sr), Some(orig_bounds)) = (union_screen_rect, union_bounds_pt) {
                            if let Some(hk) = hit_test_transform_handle(sr, start_pos) {
                                let pdf_pt = screen_to_pdf(start_pos);
                                state.handle_drag = Some(HandleDragState {
                                    kind: hk,
                                    start_pdf: pdf_pt,
                                    curr_pdf: pdf_pt,
                                    orig_bounds,
                                });
                            }
                        }
                    }
                    if state.handle_drag.is_none() {
                        let started_in_margin = !page_rect.contains(start_pos);
                        let start_marquee = match state.select_mode {
                            SelectMode::Lasso => true,
                            SelectMode::Box => {
                                alt_down
                                    || started_in_margin
                                    || state.active_tool != ActiveTool::Select
                                    || hit_test_visual_object(state, pw_pt, ph_pt, start_pos, &pdf_to_screen)
                                        .is_none()
                            }
                        };
                        if start_marquee {
                            match state.select_mode {
                                SelectMode::Box => {
                                    state.marquee_start_screen = Some(start_pos);
                                    state.marquee_curr_screen = Some(curr_pos);
                                }
                                SelectMode::Lasso => {
                                    state.lasso_points_screen.clear();
                                    state.lasso_points_screen.push(start_pos);
                                    if start_pos.distance(curr_pos) > 2.0 {
                                        state.lasso_points_screen.push(curr_pos);
                                    }
                                }
                            }
                        } else if let Some(hit) =
                            hit_test_visual_object(state, pw_pt, ph_pt, start_pos, &pdf_to_screen).cloned()
                        {
                            if !state.selected_visual_objects.contains(&hit.object_index) {
                                select_visual_object(state, &hit, false);
                            }
                            state.drag_start_pdf = Some(screen_to_pdf(start_pos));
                            state.drag_delta_pt = (0.0, 0.0);
                        }
                    }
                } else if state.active_tool == ActiveTool::AddShape && page_rect.contains(start_pos) {
                    let pdf_pt = screen_to_pdf(start_pos);
                    state.shape_draw_start_pdf = Some(pdf_pt);
                    state.shape_draw_curr_pdf = Some(screen_to_pdf(curr_pos));
                } else if matches!(
                    state.active_tool,
                    ActiveTool::BoxOcr
                        | ActiveTool::BoxCodeScan
                        | ActiveTool::BoxTableExtract
                        | ActiveTool::BoxFormulaExtract
                ) && avail.contains(start_pos)
                {
                    let (t_pg, t_rect, t_ph) = extra_page_hit_rects
                        .iter()
                        .find(|(_, r, _, _)| r.contains(start_pos))
                        .map(|&(p, r, _, ph)| (p, r, ph))
                        .unwrap_or((state.active_page, page_rect, ph_pt));
                    let sp = page_screen_to_pdf(t_rect, t_ph, px_per_pt, start_pos);
                    let cp = page_screen_to_pdf(t_rect, t_ph, px_per_pt, curr_pos);
                    state.box_region_drag_start_pt = Some((t_pg, sp.0, sp.1));
                    state.box_region_drag_curr_pt = Some((t_pg, cp.0, cp.1));
                } else if state.active_tool == ActiveTool::Measure && avail.contains(start_pos) {
                    let pdf_pt = screen_to_pdf(start_pos);
                    state.measure_anchor_pt = Some(pdf_pt);
                    let end_raw = screen_to_pdf(curr_pos);
                    state.measure_current_pt = Some(if shift_down {
                        snap_measure_angle(pdf_pt, end_raw)
                    } else {
                        end_raw
                    });
                }
            }
        }

        if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(pos) = latest_pos.or(pointer_pos) {
                if let Some(hd) = state.handle_drag.as_mut() {
                    hd.curr_pdf = screen_to_pdf(pos);
                } else if let Some((sx, sy)) = state.drag_start_pdf {
                    let (px, py) = screen_to_pdf(pos);
                    state.drag_delta_pt = (px - sx, py - sy);
                } else if state.marquee_start_screen.is_some() {
                    state.marquee_curr_screen = Some(pos);
                } else if !state.lasso_points_screen.is_empty() {
                    let last = state.lasso_points_screen.last().copied().unwrap_or(pos);
                    if last.distance(pos) > 3.0 {
                        state.lasso_points_screen.push(pos);
                    }
                } else if state.shape_draw_start_pdf.is_some() {
                    state.shape_draw_curr_pdf = Some(screen_to_pdf(pos));
                } else if state.box_ocr_select_start_pt.is_some() {
                    state.box_ocr_select_curr_pt = Some(screen_to_pdf(pos));
                } else if let Some((t_pg, _, _)) = state.box_region_drag_start_pt {
                    let (t_rect, t_ph) = if t_pg == state.active_page {
                        (page_rect, ph_pt)
                    } else {
                        extra_page_hit_rects
                            .iter()
                            .find(|(p, _, _, _)| *p == t_pg)
                            .map(|&(_, r, _, ph)| (r, ph))
                            .unwrap_or((page_rect, ph_pt))
                    };
                    let cp = page_screen_to_pdf(t_rect, t_ph, px_per_pt, pos);
                    state.box_region_drag_curr_pt = Some((t_pg, cp.0, cp.1));
                } else if let Some(a) = state.measure_anchor_pt {
                    let end_raw = screen_to_pdf(pos);
                    state.measure_current_pt = Some(if shift_down {
                        snap_measure_angle(a, end_raw)
                    } else {
                        end_raw
                    });
                }
            }
        }

        if response.drag_stopped() {
            if let (Some((sx, sy)), Some((cx, cy))) = (
                state.box_ocr_select_start_pt.take(),
                state.box_ocr_select_curr_pt.take(),
            ) {
                let min_x = sx.min(cx);
                let max_x = sx.max(cx);
                let min_y = sy.min(cy);
                let max_y = sy.max(cy);
                if !shift_down {
                    state.box_ocr_selected_words.clear();
                }
                if let Some(res) = &state.box_ocr_result {
                    for (i, w) in res.words.iter().enumerate() {
                        let wx0 = w.x_pt;
                        let wx1 = w.x_pt + w.width_pt;
                        let wy0 = w.y_pt;
                        let wy1 = w.y_pt + w.height_pt;
                        if wx1 >= min_x && wx0 <= max_x && wy1 >= min_y && wy0 <= max_y {
                            state.box_ocr_selected_words.insert(i);
                        }
                    }
                }
            } else if let Some(hd) = state.handle_drag.take() {
                match hd.kind {
                    TransformHandleKind::Rotate => {
                        let deg = compute_drag_rotation_deg(&hd, shift_down);
                        if deg.abs() > 0.2 {
                            apply_object_transform(
                                state,
                                ObjectTransform::RotateDeg(deg),
                                &format!("Rotated {:.1}°", deg),
                            );
                        }
                    }
                    _ => {
                        let [nx, ny, nw, nh] =
                            compute_resized_bounds(&hd, shift_down || state.aspect_lock);
                        apply_object_transform(
                            state,
                            ObjectTransform::SetBounds {
                                x_pt: nx,
                                y_pt: ny,
                                width_pt: nw,
                                height_pt: nh,
                            },
                            "Resized selection",
                        );
                    }
                }
            } else if state.drag_start_pdf.is_some() {
                let (dx_pt, dy_pt) = state.drag_delta_pt;
                state.drag_start_pdf = None;
                state.drag_delta_pt = (0.0, 0.0);
                if dx_pt.abs() > 0.5 || dy_pt.abs() > 0.5 {
                    apply_object_transform(
                        state,
                        ObjectTransform::Translate { dx_pt, dy_pt },
                        "Moved selection",
                    );
                }
            } else if let (Some(ms), Some(mc)) =
                (state.marquee_start_screen.take(), state.marquee_curr_screen.take())
            {
                let mr = egui::Rect::from_two_pos(ms, mc);
                if mr.width() > 3.0 || mr.height() > 3.0 {
                    if !shift_down {
                        state.clear_transient_selection();
                    }
                    let mut all_pages_vis = vec![(state.active_page, page_rect, pw_pt, ph_pt)];
                    all_pages_vis.extend(extra_page_hit_rects.iter().copied());
                    for (pg, pr, pw, ph) in all_pages_vis {
                        if !mr.intersects(pr.expand(4.0)) {
                            continue;
                        }
                        if let Some(layout) = state.get_or_inspect_page_visual(pg) {
                            for o in &layout.objects {
                                if is_page_background_obj(o, pw, ph) {
                                    continue;
                                }
                                let or = page_pdf_to_screen(pr, ph, px_per_pt, o.x_pt, o.y_pt, o.width_pt, o.height_pt);
                                if mr.intersects(or) {
                                    state.select_on_page(pg, o.object_index);
                                }
                            }
                        }
                    }
                    let total_sel = state.total_selected_count();
                    if total_sel > 0 {
                        state.active_tool = ActiveTool::Select;
                    }
                    state.log(format!("Box selected {total_sel} object(s)"));
                }
            } else if !state.lasso_points_screen.is_empty() {
                let poly = std::mem::take(&mut state.lasso_points_screen);
                if poly.len() >= 3 {
                    if !shift_down {
                        state.clear_transient_selection();
                    }
                    let mut all_pages_vis = vec![(state.active_page, page_rect, pw_pt, ph_pt)];
                    all_pages_vis.extend(extra_page_hit_rects.iter().copied());
                    for (pg, pr, pw, ph) in all_pages_vis {
                        if let Some(layout) = state.get_or_inspect_page_visual(pg) {
                            for o in &layout.objects {
                                if is_page_background_obj(o, pw, ph) {
                                    continue;
                                }
                                let or = page_pdf_to_screen(pr, ph, px_per_pt, o.x_pt, o.y_pt, o.width_pt, o.height_pt);
                                if object_hits_lasso(or, &poly) {
                                    state.select_on_page(pg, o.object_index);
                                }
                            }
                        }
                    }
                    let total_sel = state.total_selected_count();
                    if total_sel > 0 {
                        state.active_tool = ActiveTool::Select;
                    }
                    state.log(format!("Lasso selected {total_sel} object(s)"));
                }
            } else if let (Some((sx, sy)), Some((cx, cy))) = (
                state.shape_draw_start_pdf.take(),
                state.shape_draw_curr_pdf.take(),
            ) {
                let (x_pt, y_pt, w_pt, h_pt) = match state.active_shape_kind {
                    ShapeKind::Line | ShapeKind::Arrow | ShapeKind::DoubleArrow => (sx, sy, cx - sx, cy - sy),
                    _ => (
                        sx.min(cx),
                        sy.min(cy),
                        (cx - sx).abs().max(12.0),
                        (cy - sy).abs().max(12.0),
                    ),
                };
                if let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) {
                    let spec = ShapeSpec {
                        kind: state.active_shape_kind,
                        x_pt,
                        y_pt,
                        width_pt: w_pt,
                        height_pt: h_pt,
                        fill_rgba: if state.shape_fill_enabled {
                            Some(state.shape_fill_rgba)
                        } else {
                            None
                        },
                        stroke_rgba: if state.shape_stroke_enabled {
                            Some(state.shape_stroke_rgba)
                        } else {
                            None
                        },
                        stroke_width_pt: state.shape_stroke_width,
                        corner_radius_pt: state.shape_corner_radius,
                    };
                    match state.renderer.add_shape_object(&bytes, state.active_page, &spec) {
                        Ok(nb) => {
                            state.apply_pdfium_mutation("Added vector shape", nb);
                            if let Some(last) = state.visual_layout.objects.last().map(|o| o.object_index) {
                                state.set_single_visual_selection(Some(last));
                            }
                            state.active_tool = ActiveTool::Select;
                        }
                        Err(e) => state.log(format!("Add shape failed: {e}")),
                    }
                }
            } else if matches!(
                state.active_tool,
                ActiveTool::BoxOcr
                    | ActiveTool::BoxCodeScan
                    | ActiveTool::BoxTableExtract
                    | ActiveTool::BoxFormulaExtract
            ) {
                if let (Some((t_pg, sx, sy)), Some((_, cx, cy))) = (
                    state.box_region_drag_start_pt.take(),
                    state.box_region_drag_curr_pt.take(),
                ) {
                    let (t_pw, t_ph) = if t_pg == state.active_page {
                        (pw_pt, ph_pt)
                    } else {
                        extra_page_hit_rects
                            .iter()
                            .find(|(p, _, _, _)| *p == t_pg)
                            .map(|&(_, _, pw, ph)| (pw, ph))
                            .unwrap_or((pw_pt, ph_pt))
                    };
                    let bx = sx.min(cx).clamp(0.0, t_pw);
                    let by = sy.min(cy).clamp(0.0, t_ph);
                    let bw = (sx.max(cx).clamp(0.0, t_pw) - bx).max(0.0);
                    let bh = (sy.max(cy).clamp(0.0, t_ph) - by).max(0.0);
                    if bw > 6.0 && bh > 6.0 {
                        match state.active_tool {
                            ActiveTool::BoxOcr => {
                                state.start_box_ocr(t_pg, [bx, by, bw, bh]);
                            }
                            ActiveTool::BoxCodeScan => {
                                if let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) {
                                    match state.renderer.render_region_image(&bytes, t_pg, [bx, by, bw, bh], 300) {
                                        Ok(img) => {
                                            let decoded = pede_ef_core::ops::codes::scan_codes_in_image(&img);
                                            state.codes_state.decoded = decoded;
                                            state.codes_state.source_label = format!("Box Scan Page {} ({bw:.0}x{bh:.0} pt)", t_pg + 1);
                                            state.codes_state.source_rect = Some([bx, by, bx + bw, by + bh]);
                                            state.codes_state.active_tab = 0;
                                            state.focus_panel(pede_ef_plugin_api::PanelId::Codes);
                                            state.log(format!(
                                                "Box QR/Barcode scan found {} code(s)",
                                                state.codes_state.decoded.len()
                                            ));
                                        }
                                        Err(e) => state.log(format!("Box code scan render failed: {e}")),
                                    }
                                }
                                state.active_tool = ActiveTool::Select;
                            }
                            ActiveTool::BoxTableExtract => {
                                state.extract_tables_for_pages(&[t_pg], Some([bx, by, bw, bh]), true);
                                state.active_tool = ActiveTool::Select;
                            }
                            ActiveTool::BoxFormulaExtract => {
                                state.extract_formulas_for_page(t_pg, Some([bx, by, bw, bh]), true);
                                state.active_tool = ActiveTool::Select;
                            }
                            _ => {}
                        }
                    }
                }
            } else if state.active_tool == ActiveTool::Measure {
                if let (Some(a), Some(b)) = (state.measure_anchor_pt, state.measure_current_pt) {
                    let dist_pt = ((b.0 - a.0).hypot(b.1 - a.1)).abs();
                    if dist_pt > 2.0 {
                        commit_measure_segment(state, a, b);
                    }
                }
            }
        }

        // Right-click pre-selection so context menu acts on hovered object immediately
        if response.secondary_clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if page_rect.contains(pos) {
                    if let Some(hit) =
                        hit_test_visual_object(state, pw_pt, ph_pt, pos, &pdf_to_screen).cloned()
                    {
                        if !state.selected_visual_objects.contains(&hit.object_index) {
                            select_visual_object(state, &hit, false);
                        }
                    }
                }
            }
        }

        // Click / double-click interaction
        let box_ocr_active_on_page = state
            .box_ocr_result
            .as_ref()
            .is_some_and(|r| r.page_index == state.active_page);
        if response.double_clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if box_ocr_active_on_page {
                    if let Some(res) = &state.box_ocr_result {
                        if let Some((_wi, w)) = res.words.iter().enumerate().find(|(_, w)| {
                            pdf_to_screen(w.x_pt, w.y_pt, w.width_pt, w.height_pt).contains(pos)
                        }) {
                            let target_line = w.line_index;
                            for (i, word) in res.words.iter().enumerate() {
                                if word.line_index == target_line {
                                    state.box_ocr_selected_words.insert(i);
                                }
                            }
                        }
                    }
                } else if page_rect.contains(pos) {
                    if let Some(hit) =
                        hit_test_visual_object(state, pw_pt, ph_pt, pos, &pdf_to_screen).cloned()
                    {
                        select_visual_object(state, &hit, true);
                    }
                }
            }
        } else if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if box_ocr_active_on_page {
                    let hit_word = state.box_ocr_result.as_ref().and_then(|res| {
                        res.words.iter().enumerate().find_map(|(i, w)| {
                            let r = pdf_to_screen(w.x_pt, w.y_pt, w.width_pt, w.height_pt);
                            r.expand(2.0).contains(pos).then_some(i)
                        })
                    });
                    if let Some(wi) = hit_word {
                        if state.box_ocr_selected_words.contains(&wi) {
                            state.box_ocr_selected_words.remove(&wi);
                        } else {
                            state.box_ocr_selected_words.insert(wi);
                        }
                    } else if let Some(res) = &state.box_ocr_result {
                        let cr = pdf_to_screen(
                            res.box_rect_pt[0],
                            res.box_rect_pt[1],
                            res.box_rect_pt[2],
                            res.box_rect_pt[3],
                        );
                        if !cr.contains(pos) {
                            state.box_ocr_result = None;
                            state.box_ocr_selected_words.clear();
                        }
                    }
                } else if state.active_tool == ActiveTool::Measure && avail.contains(pos) {
                    let (pdf_x, pdf_y) = screen_to_pdf(pos);
                    handle_measure_click(state, (pdf_x, pdf_y), shift_down);
                } else if state.measure_anchor_pt.is_none()
                    && let Some(hit_mid) = state
                        .measure_segments
                        .iter()
                        .filter(|s| s.page_index == state.active_page)
                        .find_map(|s| {
                            let p0 = pdf_to_screen(s.start_pt.0, s.start_pt.1, 0.0, 0.0).center();
                            let p1 = pdf_to_screen(s.end_pt.0, s.end_pt.1, 0.0, 0.0).center();
                            let mid = egui::pos2((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
                            (p0.distance(pos) < 10.0
                                || p1.distance(pos) < 10.0
                                || mid.distance(pos) < 12.0)
                            .then_some(s.id)
                        })
                {
                    state.selected_measure_id = Some(hit_mid);
                } else if page_rect.contains(pos) {
                    let (pdf_x, pdf_y) = screen_to_pdf(pos);
                    handle_page_click(
                        state,
                        pw_pt,
                        ph_pt,
                        pdf_x,
                        pdf_y,
                        pos,
                        shift_down,
                        &pdf_to_screen,
                    );
                } else if let Some((clicked_pg, clicked_rect, _, _)) = extra_page_hit_rects
                    .iter()
                    .find(|(_, r, _, _)| r.contains(pos))
                    .copied()
                {
                    let delta = page_rect.center() - clicked_rect.center();
                    state.pan_offset += delta;
                    state.set_active_page(clicked_pg);
                } else if !shift_down {
                    state.clear_transient_selection();
                }
            }
        }

        // Accept drop from Pages panel, Clipboard Tab, or OS Files onto canvas
        let hovered_os_file = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        if let Some(drag_pg) = state.dragging_page_idx
            && pointer_pos.is_some_and(|p| outer_avail.contains(p))
        {
            draw_drop_overlay(
                ui,
                avail.shrink(8.0),
                accent,
                &format!("Drop to View Page {}", drag_pg + 1),
                "Release to open this page in the active document view",
            );
            if any_released {
                state.dragging_page_idx = None;
                state.set_active_page(drag_pg);
            }
        } else if pointer_in_canvas && (state.dragging_clipboard_id.is_some() || hovered_os_file) {
            let (headline, sub) = if state.dragging_clipboard_id.is_some() {
                ("Drop Clipboard Object onto Page", "Release to place at cursor position")
            } else {
                ("Drop Image / PDF onto Canvas", "Images place on page; PDFs open in new tab")
            };
            draw_drop_overlay(ui, avail.shrink(8.0), accent, headline, sub);

            if any_released {
                if let (Some(cid), Some(pos)) = (state.dragging_clipboard_id.take(), pointer_pos) {
                    let (px, py) = screen_to_pdf(pos);
                    state.paste_clipboard_item(cid, Some((px, py)));
                }
            }
        }

        // Detailed Figma-like right-click context menu for canvas / objects
        let ctx_pos = pointer_pos.map(screen_to_pdf);
        response.context_menu(|ui| {
            show_object_context_menu(ui, state, ctx_pos);
        });

        // Render committed & active point-to-point distance measurement lines
        draw_measurements(
            ui,
            &painter,
            state,
            &pdf_to_screen,
            accent,
        );

        // Render PowerToys-style Box OCR darkened mask, selectable words, and floating bar
        draw_box_ocr_overlay(ui, &painter, state, avail, &pdf_to_screen, accent);

        // Render 4-edge calibrated rulers (Top, Bottom, Left, Right)
        if ruler_thickness > 0.0 {
            draw_four_edge_rulers(
                ui,
                state,
                outer_avail,
                ruler_thickness,
                page_rect,
                pw_pt,
                ph_pt,
                px_per_pt,
                pointer_pos.filter(|p| outer_avail.contains(*p)),
                accent,
            );
        }

        show_inline_text_editor(ui.ctx(), state, avail, &pdf_to_screen);
}

fn selection_handle_rects(r: egui::Rect) -> [(TransformHandleKind, egui::Rect); 8] {
    let s = egui::Vec2::splat(7.0);
    [
        (TransformHandleKind::TopLeft, egui::Rect::from_center_size(r.left_top(), s)),
        (TransformHandleKind::Top, egui::Rect::from_center_size(r.center_top(), s)),
        (TransformHandleKind::TopRight, egui::Rect::from_center_size(r.right_top(), s)),
        (TransformHandleKind::Right, egui::Rect::from_center_size(r.right_center(), s)),
        (TransformHandleKind::BottomRight, egui::Rect::from_center_size(r.right_bottom(), s)),
        (TransformHandleKind::Bottom, egui::Rect::from_center_size(r.center_bottom(), s)),
        (TransformHandleKind::BottomLeft, egui::Rect::from_center_size(r.left_bottom(), s)),
        (TransformHandleKind::Left, egui::Rect::from_center_size(r.left_center(), s)),
    ]
}

fn hit_test_transform_handle(sr: egui::Rect, pos: egui::Pos2) -> Option<TransformHandleKind> {
    for (kind, hr) in selection_handle_rects(sr) {
        if hr.expand(3.5).contains(pos) {
            return Some(kind);
        }
    }
    // Outer-corner Figma rotation zones (12px square just outside each corner)
    let rot_zones = [
        sr.left_top() + egui::vec2(-9.0, -9.0),
        sr.right_top() + egui::vec2(9.0, -9.0),
        sr.right_bottom() + egui::vec2(9.0, 9.0),
        sr.left_bottom() + egui::vec2(-9.0, 9.0),
    ];
    for rz in rot_zones {
        if egui::Rect::from_center_size(rz, egui::vec2(14.0, 14.0)).contains(pos) {
            return Some(TransformHandleKind::Rotate);
        }
    }
    None
}

fn compute_resized_bounds(hd: &HandleDragState, lock_aspect: bool) -> [f64; 4] {
    let [ox, oy, ow, oh] = hd.orig_bounds;
    let dx = hd.curr_pdf.0 - hd.start_pdf.0;
    let dy = hd.curr_pdf.1 - hd.start_pdf.1;

    let mut nx0 = ox;
    let mut ny0 = oy;
    let mut nx1 = ox + ow;
    let mut ny1 = oy + oh;

    match hd.kind {
        TransformHandleKind::Left => nx0 = (ox + dx).min(nx1 - 4.0),
        TransformHandleKind::Right => nx1 = (ox + ow + dx).max(nx0 + 4.0),
        TransformHandleKind::Top => ny1 = (oy + oh + dy).max(ny0 + 4.0),
        TransformHandleKind::Bottom => ny0 = (oy + dy).min(ny1 - 4.0),
        TransformHandleKind::TopLeft => {
            nx0 = (ox + dx).min(nx1 - 4.0);
            ny1 = (oy + oh + dy).max(ny0 + 4.0);
        }
        TransformHandleKind::TopRight => {
            nx1 = (ox + ow + dx).max(nx0 + 4.0);
            ny1 = (oy + oh + dy).max(ny0 + 4.0);
        }
        TransformHandleKind::BottomLeft => {
            nx0 = (ox + dx).min(nx1 - 4.0);
            ny0 = (oy + dy).min(ny1 - 4.0);
        }
        TransformHandleKind::BottomRight => {
            nx1 = (ox + ow + dx).max(nx0 + 4.0);
            ny0 = (oy + dy).min(ny1 - 4.0);
        }
        TransformHandleKind::Rotate => {}
    }

    let mut w = (nx1 - nx0).max(4.0);
    let mut h = (ny1 - ny0).max(4.0);
    if lock_aspect
        && matches!(
            hd.kind,
            TransformHandleKind::TopLeft
                | TransformHandleKind::TopRight
                | TransformHandleKind::BottomLeft
                | TransformHandleKind::BottomRight
        )
    {
        let ratio = (ow / oh.max(1e-4)).max(0.01);
        if (w / ow - 1.0).abs() > (h / oh - 1.0).abs() {
            h = (w / ratio).max(4.0);
        } else {
            w = (h * ratio).max(4.0);
        }
        if matches!(hd.kind, TransformHandleKind::TopLeft | TransformHandleKind::BottomLeft) {
            nx0 = ox + ow - w;
        }
        if matches!(hd.kind, TransformHandleKind::BottomLeft | TransformHandleKind::BottomRight) {
            ny0 = oy + oh - h;
        }
    }
    [nx0, ny0, w, h]
}

fn compute_drag_rotation_deg(hd: &HandleDragState, snap_15: bool) -> f32 {
    let [ox, oy, ow, oh] = hd.orig_bounds;
    let cx = ox + ow * 0.5;
    let cy = oy + oh * 0.5;
    let a0 = (hd.start_pdf.1 - cy).atan2(hd.start_pdf.0 - cx);
    let a1 = (hd.curr_pdf.1 - cy).atan2(hd.curr_pdf.0 - cx);
    // PDF Y increases upward, so clockwise screen rotation = -(a1 - a0)
    let mut deg = -(a1 - a0).to_degrees() as f32;
    if snap_15 {
        deg = (deg / 15.0).round() * 15.0;
    }
    deg
}

fn point_in_polygon(p: egui::Pos2, poly: &[egui::Pos2]) -> bool {
    let mut inside = false;
    let mut j = poly.len().saturating_sub(1);
    for i in 0..poly.len() {
        let pi = poly[i];
        let pj = poly[j];
        let intersect = ((pi.y > p.y) != (pj.y > p.y))
            && (p.x < (pj.x - pi.x) * (p.y - pi.y) / (pj.y - pi.y + 1e-6) + pi.x);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn object_hits_lasso(or: egui::Rect, poly: &[egui::Pos2]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let test_pts = [
        or.center(),
        or.left_top(),
        or.right_top(),
        or.left_bottom(),
        or.right_bottom(),
        or.center_top(),
        or.center_bottom(),
        or.left_center(),
        or.right_center(),
    ];
    test_pts.into_iter().any(|p| point_in_polygon(p, poly))
        || poly.iter().any(|p| or.contains(*p))
}

fn is_page_background_obj(o: &VisualPageObject, pw_pt: f64, ph_pt: f64) -> bool {
    o.kind == VisualObjectKind::Path
        && pw_pt > 1.0
        && ph_pt > 1.0
        && o.width_pt >= pw_pt * 0.90
        && o.height_pt >= ph_pt * 0.90
}

fn show_object_context_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    cursor_pdf: Option<(f64, f64)>,
) {
    let count = state.selected_visual_objects.len();
    if count == 0 {
        if let Some(cid) = state.active_clipboard_id {
            if ui.button("Paste from Clipboard Here (Ctrl+V)").clicked() {
                state.paste_clipboard_item(cid, cursor_pdf);
                ui.close();
            }
        } else {
            ui.label("No object selected");
        }
        if ui.button("Add Blank Text Box Here").clicked() {
            if let Some((px, py)) = cursor_pdf {
                let before = state.snapshot_before_mutation();
                let page = state.active_page;
                let spec = TextBoxSpec {
                    x_pt: px,
                    y_pt: (py - 32.0).max(0.0),
                    width_pt: 220.0,
                    height_pt: 48.0,
                    text: state.textbox_draft.clone(),
                    font_name: state.textbox_font.clone(),
                    font_size: state.textbox_size,
                    color_rgb: [0, 0, 0],
                    bg_color_rgb: None,
                    border_color_rgb: None,
                    rotation_deg: 0.0,
                    align: TextAlign::Left,
                };
                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                    if add_text_box(doc, page, &spec).is_ok() {
                        state.commit_mutation("Added text box", before);
                        state.active_tool = ActiveTool::Select;
                    }
                }
            }
            ui.close();
        }
        ui.separator();
        if ui.button("Open Layers Tab").clicked() {
            state.focus_panel(pede_ef_plugin_api::PanelId::Layers);
            ui.close();
        }
        if ui.button("OCR Scan This Page...").clicked() {
            state.start_ocr_scan(vec![state.active_page], None);
            ui.close();
        }
        if ui.button("Add Watermark...").clicked() {
            state.show_watermark_modal = true;
            ui.close();
        }
        return;
    }

    if let Some([bx, by, bw, bh]) = state.selection_union_bounds_pt() {
        let header = if count == 1 {
            let kind = state
                .selected_visual_object()
                .map(|o| format!("{:?}", o.kind))
                .unwrap_or_else(|| "Object".into());
            format!("{kind} · {bw:.1} × {bh:.1} pt @ ({bx:.1}, {by:.1})")
        } else {
            format!("{count} Objects · {bw:.1} × {bh:.1} pt")
        };
        ui.small(header);
        ui.separator();
    }

    let primary_is_text = state
        .selected_visual_object()
        .is_some_and(|o| o.kind == VisualObjectKind::Text);
    if primary_is_text {
        if ui.button("Edit Text (Original Font)").clicked() {
            state.inline_edit_active = true;
            state.inline_edit_request_focus = true;
            ui.close();
        }
        if ui.button("Copy Text Formatting (Ctrl+Alt+C)").clicked() {
            copy_text_formatting(state);
            ui.close();
        }
        if state.copied_text_style.is_some()
            && ui.button("Paste Text Formatting (Ctrl+Alt+V)").clicked()
        {
            paste_text_formatting(state);
            ui.close();
        }
        ui.separator();
    }

    if ui.button("Copy to Clipboard (Ctrl+C)").clicked() {
        state.copy_selection_to_clipboard();
        ui.close();
    }
    if let Some(cid) = state.active_clipboard_id {
        if ui.button("Paste Clipboard Here (Ctrl+V)").clicked() {
            state.paste_clipboard_item(cid, cursor_pdf);
            ui.close();
        }
    }
    if ui.button("Duplicate Selection (Ctrl+D)").clicked() {
        state.duplicate_selection();
        ui.close();
    }

    ui.menu_button("Select Similar...", |ui| {
        let kind = state.selected_visual_object().map(|o| o.kind);
        if kind == Some(VisualObjectKind::Image)
            && ui.button("Select Same Images").clicked()
        {
            state.select_similar_objects(SelectSimilarMode::SameImage);
            ui.close();
        }
        if kind == Some(VisualObjectKind::Text) {
            if ui.button("Select Same Text Content").clicked() {
                state.select_similar_objects(SelectSimilarMode::SameTextContent);
                ui.close();
            }
            if ui.button("Select Same Font & Formatting").clicked() {
                state.select_similar_objects(SelectSimilarMode::SameTextFormatting);
                ui.close();
            }
        }
        if ui.button("Select Same Color").clicked() {
            state.select_similar_objects(SelectSimilarMode::SameColor);
            ui.close();
        }
    });

    ui.separator();
    ui.menu_button("Align...", |ui| {
        if ui.button("Align Left (Alt+A)").clicked() {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Left), "Align Left");
            ui.close();
        }
        if ui.button("Align Center H (Alt+H)").clicked() {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::CenterH), "Align Center H");
            ui.close();
        }
        if ui.button("Align Right (Alt+D)").clicked() {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Right), "Align Right");
            ui.close();
        }
        if ui.button("Align Top (Alt+W)").clicked() {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Top), "Align Top");
            ui.close();
        }
        if ui.button("Align Center V (Alt+V)").clicked() {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::CenterV), "Align Center V");
            ui.close();
        }
        if ui.button("Align Bottom (Alt+S)").clicked() {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Bottom), "Align Bottom");
            ui.close();
        }
    });

    ui.menu_button("Transform...", |ui| {
        if ui.button("Flip Horizontal (Shift+H)").clicked() {
            apply_object_transform(state, ObjectTransform::FlipHorizontal, "Flip Horizontal");
            ui.close();
        }
        if ui.button("Flip Vertical (Shift+V)").clicked() {
            apply_object_transform(state, ObjectTransform::FlipVertical, "Flip Vertical");
            ui.close();
        }
        if ui.button("Rotate +90°").clicked() {
            apply_object_transform(state, ObjectTransform::RotateDeg(90.0), "Rotate +90°");
            ui.close();
        }
        if ui.button("Rotate -90°").clicked() {
            apply_object_transform(state, ObjectTransform::RotateDeg(-90.0), "Rotate -90°");
            ui.close();
        }
        if ui.button("Rotate 180°").clicked() {
            apply_object_transform(state, ObjectTransform::RotateDeg(180.0), "Rotate 180°");
            ui.close();
        }
    });

    ui.menu_button("Arrange Layer...", |ui| {
        if ui.button("Bring to Front (])").clicked() {
            apply_layer_order_action(state, LayerOrderOp::BringToFront, "Bring to Front (])");
            ui.close();
        }
        if ui.button("Bring Forward (Ctrl+])").clicked() {
            apply_layer_order_action(state, LayerOrderOp::BringForward, "Bring Forward (Ctrl+])");
            ui.close();
        }
        if ui.button("Send Backward (Ctrl+[)").clicked() {
            apply_layer_order_action(state, LayerOrderOp::SendBackward, "Send Backward (Ctrl+[)");
            ui.close();
        }
        if ui.button("Send to Back ([)").clicked() {
            apply_layer_order_action(state, LayerOrderOp::SendToBack, "Send to Back ([)");
            ui.close();
        }
    });

    if ui.button("Embed Link on Selection...").clicked() {
        open_add_link_for_selection(state);
        ui.close();
    }
    if ui.button("Scan QR / Barcode").clicked() {
        trigger_qr_scan_selection(state);
        ui.close();
    }

    let selected_is_img = state
        .selected_visual_object()
        .is_some_and(|o| o.kind == VisualObjectKind::Image);
    if selected_is_img {
        let obj_idx = state.selected_visual_object().map(|o| o.object_index).unwrap_or(0);
        ui.menu_button("Raw Image...", |ui| {
            for (mode, label) in [
                (ImageExtractMode::RawOriginal, "Extract Original Raw File (Untouched)"),
                (ImageExtractMode::ProcessedTransparent, "Extract Transparent PNG (With Alpha)"),
                (ImageExtractMode::ProcessedWhiteBg, "Extract White-Background PNG"),
            ] {
                if ui.button(label).clicked() {
                    extract_selected_visual_image_dialog(state, obj_idx, mode);
                    ui.close();
                }
            }
            if ui.button("Copy Image to OS Clipboard").clicked() {
                copy_visual_image_to_clipboard(state, obj_idx);
                ui.close();
            }
        });
    } else if let Some(ii) = state.selected_image_idx {
        if let Some(im) = state.page_images.get(ii).cloned() {
            if ui.button("Copy Image to OS Clipboard").clicked() {
                copy_image_to_clipboard(state, im.object_id);
                ui.close();
            }
        }
    }
    if let Some(vi) = state.selected_vector_idx {
        if let Some(vo) = state.page_vectors.get(vi).cloned() {
            let ph = state.visual_layout.height_pt.max(792.0);
            if ui.button("Copy Vector as SVG").clicked() {
                let svg = export_vector_to_svg(&vo, ph);
                copy_text_to_clipboard(state, &svg, "SVG");
                ui.close();
            }
        }
    }

    if ui.button("Open Full Inspector...").clicked() {
        state.focus_panel(pede_ef_plugin_api::PanelId::Inspector);
        ui.close();
    }
    ui.separator();
    if ui.button("Delete (Del)").clicked() {
        apply_object_transform(state, ObjectTransform::Delete, "Deleted selection");
        ui.close();
    }
}

fn hit_test_visual_object<'a>(
    state: &'a AppState,
    pw_pt: f64,
    ph_pt: f64,
    screen_pos: egui::Pos2,
    pdf_to_screen: &dyn Fn(f64, f64, f64, f64) -> egui::Rect,
) -> Option<&'a VisualPageObject> {
    let mut best: Option<(&VisualPageObject, u8, f32)> = None;
    for obj in &state.visual_layout.objects {
        if state.active_tool != ActiveTool::SelectVector && is_page_background_obj(obj, pw_pt, ph_pt) {
            continue;
        }
        if state.active_tool == ActiveTool::EditText && obj.kind != VisualObjectKind::Text {
            continue;
        }
        if state.active_tool == ActiveTool::SelectVector && obj.kind != VisualObjectKind::Path {
            continue;
        }
        if state.active_tool == ActiveTool::PlaceImage && obj.kind != VisualObjectKind::Image {
            continue;
        }
        let r = pdf_to_screen(obj.x_pt, obj.y_pt, obj.width_pt, obj.height_pt).expand(3.0);
        if !r.contains(screen_pos) {
            continue;
        }
        let area = (r.width() * r.height()).max(1.0);
        let prio = match (state.active_tool, obj.kind) {
            (ActiveTool::EditText, VisualObjectKind::Text) => 0,
            (_, VisualObjectKind::Text) => 0,
            (_, VisualObjectKind::Image) => 1,
            (_, VisualObjectKind::Form) => 2,
            (_, VisualObjectKind::Path) => 3,
        };
        let replace = match best {
            None => true,
            Some((_, bp, ba)) => (prio, area) < (bp, ba),
        };
        if replace {
            best = Some((obj, prio, area));
        }
    }
    best.map(|(o, _, _)| o)
}

fn select_visual_object(state: &mut AppState, obj: &VisualPageObject, request_focus: bool) {
    state.set_single_visual_selection(Some(obj.object_index));
    state.selected_image_idx = None;
    state.selected_vector_idx = None;
    state.selected_text_idx = None;
    state.selected_link_idx = None;
    state.missing_glyph_notice = None;

    match obj.kind {
        VisualObjectKind::Text => {
            let txt = obj.text.clone().unwrap_or_default();
            state.edit_text_buffer = txt.clone();
            state.inline_edit_active = true;
            state.inline_edit_request_focus =
                request_focus || state.active_tool == ActiveTool::EditText;
            state.selected_text_idx = state.page_text_runs.iter().position(|r| r.text == txt);
            state.log(format!(
                "Selected text \"{}\" ({} · {:.1}pt)",
                txt.chars().take(40).collect::<String>(),
                obj.font_name.as_deref().unwrap_or("Font"),
                obj.font_size_pt.unwrap_or(12.0)
            ));
        }
        VisualObjectKind::Image => {
            state.inline_edit_active = false;
            state.selected_image_idx = find_closest_image_index(state, obj);
            state.log(format!(
                "Selected image object #{} ({:.1}×{:.1}pt)",
                obj.object_index, obj.width_pt, obj.height_pt
            ));
        }
        VisualObjectKind::Path => {
            state.inline_edit_active = false;
            state.selected_vector_idx = find_closest_vector_index(state, obj);
            state.log(format!(
                "Selected vector object #{} ({:.1}×{:.1}pt)",
                obj.object_index, obj.width_pt, obj.height_pt
            ));
        }
        VisualObjectKind::Form => {
            state.inline_edit_active = false;
            state.log(format!("Selected form object #{}", obj.object_index));
        }
    }
}

fn find_closest_image_index(state: &AppState, obj: &VisualPageObject) -> Option<usize> {
    state
        .page_images
        .iter()
        .enumerate()
        .filter_map(|(i, im)| {
            let bb = im.bbox_pt?;
            let dist = (bb[0] - obj.x_pt).abs() + (bb[1] - obj.y_pt).abs();
            Some((i, dist))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn find_closest_vector_index(state: &AppState, obj: &VisualPageObject) -> Option<usize> {
    state
        .page_vectors
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let dist = (v.bbox_pt[0] - obj.x_pt).abs() + (v.bbox_pt[1] - obj.y_pt).abs();
            (i, dist)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn show_inline_text_editor(
    ctx: &egui::Context,
    state: &mut AppState,
    canvas_rect: egui::Rect,
    pdf_to_screen: &dyn Fn(f64, f64, f64, f64) -> egui::Rect,
) {
    if !state.inline_edit_active || state.selected_visual_objects.len() > 1 {
        return;
    }
    let Some(obj) = state.selected_visual_object().cloned() else {
        return;
    };
    if obj.kind != VisualObjectKind::Text {
        return;
    }

    let box_rect = pdf_to_screen(obj.x_pt, obj.y_pt, obj.width_pt, obj.height_pt);
    let anchor_x = box_rect
        .left()
        .clamp(canvas_rect.left() + 8.0, (canvas_rect.right() - 340.0).max(canvas_rect.left() + 8.0));
    let mut anchor_y = box_rect.bottom() + 6.0;
    if anchor_y + 72.0 > canvas_rect.bottom() {
        anchor_y = (box_rect.top() - 74.0).max(canvas_rect.top() + 8.0);
    }

    let bg = to_color32(&state.theme.active.colors.panel_bg);
    let accent = to_color32(&state.theme.active.colors.accent);
    let font_label = obj.font_name.as_deref().unwrap_or("Original Font");
    let font_sz = obj.font_size_pt.unwrap_or(12.0);

    egui::Area::new(egui::Id::unique("pede_ef_inline_text_editor"))
        .fixed_pos(egui::pos2(anchor_x, anchor_y))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(bg)
                .stroke(egui::Stroke::new(1.5, accent))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(328.0);
                    ui.horizontal(|ui| {
                        ui.small(format!("{font_label} · {font_sz:.1}pt"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::icons::danger_icon_button(
                                ui,
                                IconKind::Close,
                                18.0,
                                "Cancel inline text edit",
                            )
                            .clicked()
                            {
                                state.inline_edit_active = false;
                            }
                        });
                    });

                    let mut enter_commit = false;
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut state.edit_text_buffer)
                                .desired_width(244.0)
                                .hint_text("Edit in original font..."),
                        );
                        if state.inline_edit_request_focus {
                            resp.request_focus();
                            state.inline_edit_request_focus = false;
                        }
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            enter_commit = true;
                        }
                        if ui.button("Apply").clicked() {
                            enter_commit = true;
                        }
                    });
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        state.clear_transient_selection();
                    }
                    if enter_commit {
                        commit_inline_text_edit(state);
                    }
                    if let Some(notice) = &state.missing_glyph_notice {
                        ui.colored_label(egui::Color32::from_rgb(245, 158, 11), notice);
                    }
                });
        });
}

fn handle_canvas_shortcuts(ctx: &egui::Context, state: &mut AppState) {
    if state.handle.is_none() {
        return;
    }

    let any_modal_open = state.show_merge_modal
        || state.show_print_modal
        || state.show_save_modal
        || state.show_watermark_modal
        || state.show_add_link_modal
        || state.show_code_scan_modal
        || state.show_calibrate_modal
        || state.show_guide_modal
        || state.show_about_modal;

    if !any_modal_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if state.box_ocr_result.is_some()
            || state.box_region_drag_start_pt.is_some()
            || state.box_ocr_select_start_pt.is_some()
            || state.box_ocr_in_progress
        {
            state.box_ocr_result = None;
            state.box_ocr_selected_words.clear();
            state.box_region_drag_start_pt = None;
            state.box_region_drag_curr_pt = None;
            state.box_ocr_select_start_pt = None;
            state.box_ocr_select_curr_pt = None;
            state.active_tool = ActiveTool::Select;
            return;
        }
        state.handle_drag = None;
        state.drag_start_pdf = None;
        state.drag_delta_pt = (0.0, 0.0);
        state.marquee_start_screen = None;
        state.marquee_curr_screen = None;
        state.lasso_points_screen.clear();
        state.shape_draw_start_pdf = None;
        state.shape_draw_curr_pdf = None;
        if state.measure_anchor_pt.is_some() {
            state.measure_anchor_pt = None;
            state.measure_current_pt = None;
            return;
        }
        if !ctx.egui_wants_keyboard_input() || state.inline_edit_active {
            state.clear_transient_selection();
            state.active_tool = ActiveTool::Select;
        }
        return;
    }

    if ctx.egui_wants_keyboard_input() {
        return;
    }

    let (ctrl, alt, shift) =
        ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.alt, i.modifiers.shift));

    // Ctrl+Alt+C / Ctrl+Alt+V: Copy / Paste text formatting
    if ctrl && alt && !shift {
        if ctx.input(|i| i.key_pressed(egui::Key::C)) {
            copy_text_formatting(state);
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::V)) {
            paste_text_formatting(state);
            return;
        }
    }

    // Ctrl+A / Ctrl+C / Ctrl+V / Ctrl+D / Ctrl+] / Ctrl+[ (Figma layer step & clipboard)
    if ctrl && !alt && !shift {
        if ctx.input(|i| i.key_pressed(egui::Key::A)) {
            let pw = state.visual_layout.width_pt;
            let ph = state.visual_layout.height_pt;
            state.selected_visual_objects = state
                .visual_layout
                .objects
                .iter()
                .filter(|o| !is_page_background_obj(o, pw, ph))
                .map(|o| o.object_index)
                .collect();
            state.selected_visual_object_index =
                state.selected_visual_objects.iter().next_back().copied();
            state.inline_edit_active = false;
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::CloseBracket)) {
            apply_layer_order_action(state, LayerOrderOp::BringForward, "Bring Forward (Ctrl+])");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::OpenBracket)) {
            apply_layer_order_action(state, LayerOrderOp::SendBackward, "Send Backward (Ctrl+[)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::D)) {
            state.duplicate_selection();
            return;
        }
    }

    // Figma alignment shortcuts: Alt + W/A/S/D/H/V (aligns selected measurement if active, else objects)
    if alt && !ctrl {
        let mut handle_align = |edge: AlignEdge, obj_label: &str| {
            if state.selected_measure_id.is_some() && !state.active_selected_indices().is_empty() {
                if state.align_selected_measurement_to_object(edge) {
                    state.log(format!("Aligned measurement to object ({obj_label})"));
                    return;
                }
            }
            apply_object_transform(state, ObjectTransform::Align(edge), obj_label);
        };
        if ctx.input(|i| i.key_pressed(egui::Key::A)) {
            handle_align(AlignEdge::Left, "Align Left (Alt+A)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::D)) {
            handle_align(AlignEdge::Right, "Align Right (Alt+D)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::W)) {
            handle_align(AlignEdge::Top, "Align Top (Alt+W)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::S)) {
            handle_align(AlignEdge::Bottom, "Align Bottom (Alt+S)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::H)) {
            handle_align(AlignEdge::CenterH, "Align Center H (Alt+H)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::V)) {
            handle_align(AlignEdge::CenterV, "Align Center V (Alt+V)");
            return;
        }
    }

    // Flip H / Flip V + Figma Zoom (Shift+1 Fit, Shift+0 100%)
    if shift && !ctrl && !alt {
        if ctx.input(|i| i.key_pressed(egui::Key::H)) {
            apply_object_transform(state, ObjectTransform::FlipHorizontal, "Flip Horizontal (Shift+H)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::V)) {
            apply_object_transform(state, ObjectTransform::FlipVertical, "Flip Vertical (Shift+V)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num1) || i.key_pressed(egui::Key::Num0)) {
            state.zoom = 1.0;
            state.pan_offset = egui::Vec2::ZERO;
            return;
        }
    }

    if !state.active_selected_indices().is_empty() {
        let step = if shift { 10.0 } else { 1.0 };
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            apply_object_transform(state, ObjectTransform::Translate { dx_pt: -step, dy_pt: 0.0 }, "Nudge Left");
        } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            apply_object_transform(state, ObjectTransform::Translate { dx_pt: step, dy_pt: 0.0 }, "Nudge Right");
        } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            apply_object_transform(state, ObjectTransform::Translate { dx_pt: 0.0, dy_pt: step }, "Nudge Up");
        } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            apply_object_transform(state, ObjectTransform::Translate { dx_pt: 0.0, dy_pt: -step }, "Nudge Down");
        } else if ctx.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            || state.shortcuts.is_pressed("edit.delete", ctx)
            || state.shortcuts.is_pressed("edit.delete_bs", ctx)
        {
            apply_object_transform(state, ObjectTransform::Delete, "Deleted selection");
        } else if !ctrl && !alt && !shift && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(vo) = state.selected_visual_object().cloned() {
                if vo.kind == VisualObjectKind::Text {
                    state.edit_text_buffer = vo.text.unwrap_or_default();
                    state.inline_edit_active = true;
                    state.inline_edit_request_focus = true;
                }
            }
        }
    }

    if !ctrl && !alt && !shift {
        if ctx.input(|i| i.key_pressed(egui::Key::CloseBracket)) {
            apply_layer_order_action(state, LayerOrderOp::BringToFront, "Bring to Front (])");
        } else if ctx.input(|i| i.key_pressed(egui::Key::OpenBracket)) {
            apply_layer_order_action(state, LayerOrderOp::SendToBack, "Send to Back ([)");
        } else if ctx.input(|i| i.key_pressed(egui::Key::V)) {
            state.active_tool = ActiveTool::Select;
        } else if ctx.input(|i| i.key_pressed(egui::Key::H)) {
            state.active_tool = ActiveTool::Pan;
        } else if ctx.input(|i| i.key_pressed(egui::Key::T)) {
            state.active_tool = ActiveTool::EditText;
        } else if ctx.input(|i| i.key_pressed(egui::Key::B)) {
            state.active_tool = ActiveTool::AddTextBox;
        } else if ctx.input(|i| i.key_pressed(egui::Key::R)) {
            state.active_tool = ActiveTool::AddShape;
        } else if ctx.input(|i| i.key_pressed(egui::Key::I)) {
            state.active_tool = ActiveTool::PlaceImage;
        } else if ctx.input(|i| i.key_pressed(egui::Key::K)) {
            state.active_tool = ActiveTool::EditLink;
        } else if ctx.input(|i| i.key_pressed(egui::Key::S)) {
            state.active_tool = ActiveTool::Sign;
        } else if ctx.input(|i| i.key_pressed(egui::Key::M)) {
            state.active_tool = ActiveTool::Measure;
        }
    }
}

fn handle_page_click(
    state: &mut AppState,
    pw_pt: f64,
    ph_pt: f64,
    pdf_x: f64,
    pdf_y: f64,
    screen_pos: egui::Pos2,
    shift_down: bool,
    pdf_to_screen: &dyn Fn(f64, f64, f64, f64) -> egui::Rect,
) {
    match state.active_tool {
        ActiveTool::Select | ActiveTool::PlaceImage | ActiveTool::SelectVector | ActiveTool::EditText => {
            if let Some(hit) =
                hit_test_visual_object(state, pw_pt, ph_pt, screen_pos, pdf_to_screen).cloned()
            {
                if shift_down && state.active_tool == ActiveTool::Select {
                    state.toggle_visual_selection(hit.object_index);
                    state.inline_edit_active = false;
                } else {
                    select_visual_object(state, &hit, false);
                }
                return;
            }
            if state.active_tool == ActiveTool::PlaceImage {
                if let Some(img_bytes) = state.pending_image_bytes.clone() {
                    let placement = fit_image_placement(&img_bytes, pdf_x, pdf_y, 140.0, true);
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        let res = add_image_to_page(doc, page, &img_bytes, placement);
                        if let Ok(name) = res {
                            state.commit_mutation(format!("Placed image {name}"), before);
                            state.active_tool = ActiveTool::Select;
                        }
                    }
                }
            } else if !shift_down {
                state.clear_transient_selection();
            }
        }
        ActiveTool::AddShape => {
            if let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) {
                let spec = ShapeSpec {
                    kind: state.active_shape_kind,
                    x_pt: pdf_x - 50.0,
                    y_pt: (pdf_y - 30.0).max(0.0),
                    width_pt: 100.0,
                    height_pt: 60.0,
                    fill_rgba: if state.shape_fill_enabled {
                        Some(state.shape_fill_rgba)
                    } else {
                        None
                    },
                    stroke_rgba: if state.shape_stroke_enabled {
                        Some(state.shape_stroke_rgba)
                    } else {
                        None
                    },
                    stroke_width_pt: state.shape_stroke_width,
                    corner_radius_pt: state.shape_corner_radius,
                };
                match state.renderer.add_shape_object(&bytes, state.active_page, &spec) {
                    Ok(nb) => {
                        state.apply_pdfium_mutation("Inserted shape", nb);
                        if let Some(last) = state.visual_layout.objects.last().map(|o| o.object_index) {
                            state.set_single_visual_selection(Some(last));
                        }
                        state.active_tool = ActiveTool::Select;
                    }
                    Err(e) => state.log(format!("Insert shape failed: {e}")),
                }
            }
        }
        ActiveTool::EditLink => {
            for (i, l) in state.page_links.iter().enumerate() {
                let [x0, y0, x1, y1] = l.rect;
                if pdf_to_screen(x0, y0, (x1 - x0).abs(), (y1 - y0).abs()).contains(screen_pos) {
                    state.selected_link_idx = Some(i);
                    state.clear_transient_selection();
                    state.selected_link_idx = Some(i);
                    return;
                }
            }
            if let Some(hit) =
                hit_test_visual_object(state, pw_pt, ph_pt, screen_pos, pdf_to_screen).cloned()
            {
                select_visual_object(state, &hit, false);
                open_add_link_for_selection(state);
            } else if !state.active_selected_indices().is_empty() {
                open_add_link_for_selection(state);
            } else {
                state.log("Select an object, text, or SVG first before adding a link");
            }
        }
        ActiveTool::AddTextBox => {
            let before = state.snapshot_before_mutation();
            let page = state.active_page;
            let spec = TextBoxSpec {
                x_pt: pdf_x,
                y_pt: (pdf_y - 40.0).max(0.0),
                width_pt: 220.0,
                height_pt: 48.0,
                text: state.textbox_draft.clone(),
                font_name: state.textbox_font.clone(),
                font_size: state.textbox_size,
                color_rgb: [0, 0, 0],
                bg_color_rgb: None,
                border_color_rgb: None,
                rotation_deg: 0.0,
                align: TextAlign::Left,
            };
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if add_text_box(doc, page, &spec).is_ok() {
                    state.commit_mutation("Added text box", before);
                    if let Some(last) = state.visual_layout.objects.last().map(|o| o.object_index) {
                        state.set_single_visual_selection(Some(last));
                    }
                    state.active_tool = ActiveTool::Select;
                }
            }
        }
        ActiveTool::Sign => {
            let before = state.snapshot_before_mutation();
            let page = state.active_page;
            let appearance = if !state.sig_strokes.is_empty() {
                SignatureAppearance::DrawnStrokes(state.sig_strokes.clone())
            } else {
                SignatureAppearance::TypedText {
                    text: state.typed_signature.clone(),
                    color_rgb: [15, 35, 115],
                }
            };
            let opts = SignatureOptions {
                signer_name: state.signer_name.clone(),
                ..Default::default()
            };
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if add_signature(
                    doc,
                    page,
                    [pdf_x, (pdf_y - 48.0).max(0.0), 180.0, 48.0],
                    &appearance,
                    &opts,
                )
                .is_ok()
                {
                    state.commit_mutation("Placed signature", before);
                    state.active_tool = ActiveTool::Select;
                }
            }
        }
        ActiveTool::Pan
        | ActiveTool::BoxOcr
        | ActiveTool::BoxCodeScan
        | ActiveTool::BoxTableExtract
        | ActiveTool::BoxFormulaExtract => {}
        ActiveTool::Measure => {
            handle_measure_click(state, (pdf_x, pdf_y), shift_down);
        }
    }
}

fn snap_measure_angle(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let dist = dx.hypot(dy);
    if dist < 1e-4 {
        return b;
    }
    let step = std::f64::consts::FRAC_PI_4;
    let snapped = (dy.atan2(dx) / step).round() * step;
    (a.0 + dist * snapped.cos(), a.1 + dist * snapped.sin())
}

fn commit_measure_segment(state: &mut AppState, a: (f64, f64), b: (f64, f64)) {
    state.add_measure_segment(a, b);
    state.measure_anchor_pt = None;
    state.measure_current_pt = None;
    let d_pt = (b.0 - a.0).hypot(b.1 - a.1);
    let px = RulerUnit::Px.from_pt(d_pt);
    state.log(format!(
        "Measured {} ({px:.1} px)",
        state.ruler_unit.format_val(d_pt)
    ));
}

fn handle_measure_click(state: &mut AppState, pt: (f64, f64), shift_down: bool) {
    if let Some(a) = state.measure_anchor_pt {
        let b = if shift_down {
            snap_measure_angle(a, pt)
        } else {
            pt
        };
        if (b.0 - a.0).hypot(b.1 - a.1) > 1.0 {
            commit_measure_segment(state, a, b);
        } else {
            state.measure_anchor_pt = None;
            state.measure_current_pt = None;
        }
    } else {
        state.measure_anchor_pt = Some(pt);
        state.measure_current_pt = Some(pt);
    }
}

fn draw_box_ocr_overlay(
    ui: &egui::Ui,
    painter: &egui::Painter,
    state: &mut AppState,
    avail: egui::Rect,
    pdf_to_screen: &dyn Fn(f64, f64, f64, f64) -> egui::Rect,
    accent: egui::Color32,
) {
    let Some(res) = state.box_ocr_result.clone() else {
        return;
    };
    if res.page_index != state.active_page {
        return;
    }
    let crop = pdf_to_screen(
        res.box_rect_pt[0],
        res.box_rect_pt[1],
        res.box_rect_pt[2],
        res.box_rect_pt[3],
    )
    .intersect(avail);
    let dim = egui::Color32::from_black_alpha(145);
    if crop.top() > avail.top() {
        painter.rect_filled(
            egui::Rect::from_min_max(avail.min, egui::pos2(avail.max.x, crop.top())),
            0.0,
            dim,
        );
    }
    if crop.bottom() < avail.bottom() {
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(avail.min.x, crop.bottom()), avail.max),
            0.0,
            dim,
        );
    }
    if crop.left() > avail.left() {
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(avail.left(), crop.top()),
                egui::pos2(crop.left(), crop.bottom()),
            ),
            0.0,
            dim,
        );
    }
    if crop.right() < avail.right() {
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(crop.right(), crop.top()),
                egui::pos2(avail.right(), crop.bottom()),
            ),
            0.0,
            dim,
        );
    }
    painter.rect_stroke(crop, 2.0, egui::Stroke::new(2.0, accent), egui::StrokeKind::Outside);

    let live_select_rect = match (state.box_ocr_select_start_pt, state.box_ocr_select_curr_pt) {
        (Some((sx, sy)), Some((cx, cy))) => Some((sx.min(cx), sy.min(cy), sx.max(cx), sy.max(cy))),
        _ => None,
    };
    for (i, w) in res.words.iter().enumerate() {
        let r = pdf_to_screen(w.x_pt, w.y_pt, w.width_pt, w.height_pt);
        let in_live = live_select_rect.is_some_and(|(lx0, ly0, lx1, ly1)| {
            w.x_pt + w.width_pt >= lx0 && w.x_pt <= lx1 && w.y_pt + w.height_pt >= ly0 && w.y_pt <= ly1
        });
        let selected = state.box_ocr_selected_words.contains(&i) || in_live;
        let fill = if selected {
            accent.linear_multiply(0.35)
        } else {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 28)
        };
        let stroke = if selected {
            egui::Stroke::new(1.4, accent)
        } else {
            egui::Stroke::new(0.8, egui::Color32::from_white_alpha(150))
        };
        painter.rect(r.expand(1.5), 2.0, fill, stroke, egui::StrokeKind::Inside);
    }

    let bar_y = if crop.bottom() + 38.0 <= avail.bottom() {
        crop.bottom() + 6.0
    } else {
        (crop.top() - 36.0).max(avail.top() + 6.0)
    };
    let bar_x = crop.left().clamp(avail.left() + 6.0, (avail.right() - 340.0).max(avail.left() + 6.0));
    egui::Area::new(egui::Id::unique("box_ocr_floating_bar"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(bar_x, bar_y))
        .show(ui.ctx(), |ui| {
            let bg = to_color32(&state.theme.active.colors.panel_bg);
            egui::Frame::NONE
                .fill(bg)
                .stroke(egui::Stroke::new(1.2, accent))
                .corner_radius(5.0)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let sel_count = state.box_ocr_selected_words.len();
                        ui.small(format!("{} words (drag box or click)", res.words.len()));
                        if ui
                            .add_enabled(sel_count > 0, egui::Button::new(format!("Copy Selected ({sel_count})")))
                            .clicked()
                        {
                            let mut txt = String::new();
                            let mut prev_line: Option<usize> = None;
                            for (i, w) in res.words.iter().enumerate() {
                                if state.box_ocr_selected_words.contains(&i) {
                                    if let Some(pl) = prev_line {
                                        txt.push(if w.line_index != pl { '\n' } else { ' ' });
                                    }
                                    txt.push_str(&w.text);
                                    prev_line = Some(w.line_index);
                                }
                            }
                            copy_text_to_clipboard(state, &txt, "selected Box OCR text");
                        }
                        if ui.button("Copy All").clicked() {
                            copy_text_to_clipboard(state, &res.full_text, "all Box OCR text");
                        }
                        if ui.button("Select All").clicked() {
                            state.box_ocr_selected_words = (0..res.words.len()).collect();
                        }
                        if ui.button("Close").clicked() {
                            state.box_ocr_result = None;
                            state.box_ocr_selected_words.clear();
                            state.box_ocr_select_start_pt = None;
                            state.box_ocr_select_curr_pt = None;
                            state.active_tool = ActiveTool::Select;
                        }
                    });
                });
        });
}

fn draw_measurements(
    _ui: &egui::Ui,
    painter: &egui::Painter,
    state: &AppState,
    pdf_to_screen: &dyn Fn(f64, f64, f64, f64) -> egui::Rect,
    accent: egui::Color32,
) {
    let mut items: Vec<(MeasureSegment, bool, bool)> = state
        .measure_segments
        .iter()
        .filter(|s| s.page_index == state.active_page)
        .map(|s| (s.clone(), false, Some(s.id) == state.selected_measure_id))
        .collect();
    if let (Some(a), Some(b)) = (state.measure_anchor_pt, state.measure_current_pt) {
        items.push((
            MeasureSegment {
                id: 0,
                page_index: state.active_page,
                label: String::new(),
                start_pt: a,
                end_pt: b,
            },
            true,
            false,
        ));
    }
    if items.is_empty() {
        return;
    }

    let badge_bg = to_color32(&state.theme.active.colors.panel_bg).gamma_multiply(0.94);
    let text_col = _ui.visuals().text_color();

    for (seg, is_live, is_selected) in items {
        let p0 = pdf_to_screen(seg.start_pt.0, seg.start_pt.1, 0.0, 0.0).center();
        let p1 = pdf_to_screen(seg.end_pt.0, seg.end_pt.1, 0.0, 0.0).center();
        let line_col = if is_live {
            egui::Color32::from_rgb(56, 189, 248)
        } else if is_selected {
            egui::Color32::from_rgb(250, 204, 21)
        } else {
            accent
        };

        painter.circle_filled(p0, if is_selected { 5.0 } else { 3.5 }, line_col);
        painter.circle_filled(p1, if is_selected { 5.0 } else { 3.5 }, line_col);

        let dir = p1 - p0;
        let len_screen = dir.length();
        if len_screen > 2.0 {
            painter.line_segment(
                [p0, p1],
                egui::Stroke::new(if is_selected { 2.8 } else { 2.0 }, line_col),
            );
            let n = egui::vec2(-dir.y / len_screen, dir.x / len_screen) * 6.0;
            painter.line_segment([p0 - n, p0 + n], egui::Stroke::new(1.5, line_col));
            painter.line_segment([p1 - n, p1 + n], egui::Stroke::new(1.5, line_col));
        }

        let dx_pt = (seg.end_pt.0 - seg.start_pt.0).abs();
        let dy_pt = (seg.end_pt.1 - seg.start_pt.1).abs();
        let dist_pt = dx_pt.hypot(dy_pt);
        let px_dist = RulerUnit::Px.from_pt(dist_pt);
        let angle = (seg.end_pt.1 - seg.start_pt.1)
            .atan2(seg.end_pt.0 - seg.start_pt.0)
            .to_degrees();
        let prefix = if seg.label.is_empty() {
            String::new()
        } else {
            format!("{} ", seg.label)
        };
        let label = format!(
            "{prefix}{} | {:.1} px ({:.1}°)",
            state.ruler_unit.format_val(dist_pt),
            px_dist,
            angle
        );

        let galley = painter.layout_no_wrap(label, egui::FontId::monospace(10.5), text_col);
        let mid = egui::pos2((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
        let pad = egui::vec2(6.0, 3.0);
        let pill = egui::Rect::from_center_size(
            mid - egui::vec2(0.0, 14.0),
            galley.size() + pad * 2.0,
        );
        painter.rect_filled(pill, 4.0, badge_bg);
        painter.rect_stroke(pill, 4.0, egui::Stroke::new(1.0, line_col), egui::StrokeKind::Inside);
        painter.galley(pill.min + pad, galley, text_col);
    }
}

fn pick_ruler_major_step(px_per_unit: f64) -> f64 {
    let steps = [
        0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0,
    ];
    for s in steps {
        if s * px_per_unit >= 48.0 {
            return s;
        }
    }
    2000.0
}

#[allow(clippy::too_many_arguments)]
fn draw_four_edge_rulers(
    ui: &egui::Ui,
    state: &AppState,
    outer: egui::Rect,
    t: f32,
    page_rect: egui::Rect,
    _pw_pt: f64,
    _ph_pt: f64,
    px_per_pt: f64,
    pointer_pos: Option<egui::Pos2>,
    accent: egui::Color32,
) {
    let painter = ui.painter_at(outer);
    let bg = to_color32(&state.theme.active.colors.panel_bg);
    let border = to_color32(&state.theme.active.colors.border);
    let tick_col = to_color32(&state.theme.active.colors.text_muted);

    let top = egui::Rect::from_min_max(
        egui::pos2(outer.min.x + t, outer.min.y),
        egui::pos2(outer.max.x - t, outer.min.y + t),
    );
    let bottom = egui::Rect::from_min_max(
        egui::pos2(outer.min.x + t, outer.max.y - t),
        egui::pos2(outer.max.x - t, outer.max.y),
    );
    let left = egui::Rect::from_min_max(
        egui::pos2(outer.min.x, outer.min.y + t),
        egui::pos2(outer.min.x + t, outer.max.y - t),
    );
    let right = egui::Rect::from_min_max(
        egui::pos2(outer.max.x - t, outer.min.y + t),
        egui::pos2(outer.max.x, outer.max.y - t),
    );

    let corners = [
        egui::Rect::from_min_size(outer.min, egui::vec2(t, t)),
        egui::Rect::from_min_size(egui::pos2(outer.max.x - t, outer.min.y), egui::vec2(t, t)),
        egui::Rect::from_min_size(egui::pos2(outer.min.x, outer.max.y - t), egui::vec2(t, t)),
        egui::Rect::from_min_size(egui::pos2(outer.max.x - t, outer.max.y - t), egui::vec2(t, t)),
    ];

    for r in [top, bottom, left, right] {
        painter.rect_filled(r, 0.0, bg);
    }
    for c_rect in corners {
        painter.rect_filled(c_rect, 0.0, bg);
        painter.rect_stroke(c_rect, 0.0, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
    }
    painter.text(
        corners[0].center(),
        egui::Align2::CENTER_CENTER,
        state.ruler_unit.label(),
        egui::FontId::monospace(9.0),
        accent,
    );

    let px_per_unit = px_per_pt * state.ruler_unit.pt_per_unit();
    if px_per_unit <= 1e-4 {
        return;
    }
    let major = pick_ruler_major_step(px_per_unit);
    let minor = major / 5.0;

    // Horizontal rulers (Top & Bottom): X relative to page left edge
    let u_start_x = ((top.min.x - page_rect.min.x) as f64) / px_per_unit;
    let u_end_x = ((top.max.x - page_rect.min.x) as f64) / px_per_unit;
    let k0_x = (u_start_x / minor).floor() as i64 - 1;
    let k1_x = (u_end_x / minor).ceil() as i64 + 1;
    let top_p = ui.painter_at(top);
    let bot_p = ui.painter_at(bottom);

    for k in k0_x..=k1_x {
        let u = (k as f64) * minor;
        let sx = page_rect.min.x + (u * px_per_unit) as f32;
        if sx < top.min.x - 1.0 || sx > top.max.x + 1.0 {
            continue;
        }
        let is_major = k.rem_euclid(5) == 0;
        let tick_len = if is_major { t * 0.42 } else { t * 0.22 };
        top_p.line_segment(
            [egui::pos2(sx, top.max.y), egui::pos2(sx, top.max.y - tick_len)],
            egui::Stroke::new(1.0, tick_col),
        );
        bot_p.line_segment(
            [egui::pos2(sx, bottom.min.y), egui::pos2(sx, bottom.min.y + tick_len)],
            egui::Stroke::new(1.0, tick_col),
        );
        if is_major {
            let lbl = format_ruler_tick(u, major);
            top_p.text(
                egui::pos2(sx + 2.0, top.min.y + 2.0),
                egui::Align2::LEFT_TOP,
                &lbl,
                egui::FontId::monospace(8.5),
                tick_col,
            );
            bot_p.text(
                egui::pos2(sx + 2.0, bottom.max.y - 2.0),
                egui::Align2::LEFT_BOTTOM,
                &lbl,
                egui::FontId::monospace(8.5),
                tick_col,
            );
        }
    }

    // Vertical rulers (Left & Right): Y downward from page top edge
    let u_start_y = ((left.min.y - page_rect.min.y) as f64) / px_per_unit;
    let u_end_y = ((left.max.y - page_rect.min.y) as f64) / px_per_unit;
    let k0_y = (u_start_y / minor).floor() as i64 - 1;
    let k1_y = (u_end_y / minor).ceil() as i64 + 1;
    let left_p = ui.painter_at(left);
    let right_p = ui.painter_at(right);

    for k in k0_y..=k1_y {
        let u = (k as f64) * minor;
        let sy = page_rect.min.y + (u * px_per_unit) as f32;
        if sy < left.min.y - 1.0 || sy > left.max.y + 1.0 {
            continue;
        }
        let is_major = k.rem_euclid(5) == 0;
        let tick_len = if is_major { t * 0.42 } else { t * 0.22 };
        left_p.line_segment(
            [egui::pos2(left.max.x, sy), egui::pos2(left.max.x - tick_len, sy)],
            egui::Stroke::new(1.0, tick_col),
        );
        right_p.line_segment(
            [egui::pos2(right.min.x, sy), egui::pos2(right.min.x + tick_len, sy)],
            egui::Stroke::new(1.0, tick_col),
        );
        if is_major {
            let lbl = format_ruler_tick(u, major);
            left_p.text(
                egui::pos2(left.min.x + 2.0, sy + 1.0),
                egui::Align2::LEFT_TOP,
                &lbl,
                egui::FontId::monospace(8.0),
                tick_col,
            );
            right_p.text(
                egui::pos2(right.max.x - 2.0, sy + 1.0),
                egui::Align2::RIGHT_TOP,
                &lbl,
                egui::FontId::monospace(8.0),
                tick_col,
            );
        }
    }

    // Live cursor tracking indicators across all 4 rulers
    if let Some(pos) = pointer_pos {
        if pos.x >= top.min.x && pos.x <= top.max.x {
            top_p.line_segment(
                [egui::pos2(pos.x, top.min.y), egui::pos2(pos.x, top.max.y)],
                egui::Stroke::new(1.2, accent),
            );
            bot_p.line_segment(
                [egui::pos2(pos.x, bottom.min.y), egui::pos2(pos.x, bottom.max.y)],
                egui::Stroke::new(1.2, accent),
            );
        }
        if pos.y >= left.min.y && pos.y <= left.max.y {
            left_p.line_segment(
                [egui::pos2(left.min.x, pos.y), egui::pos2(left.max.x, pos.y)],
                egui::Stroke::new(1.2, accent),
            );
            right_p.line_segment(
                [egui::pos2(right.min.x, pos.y), egui::pos2(right.max.x, pos.y)],
                egui::Stroke::new(1.2, accent),
            );
        }
    }

    for r in [top, bottom, left, right] {
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
    }
}

fn format_ruler_tick(val: f64, major_step: f64) -> String {
    let v = if val.abs() < 1e-6 { 0.0 } else { val };
    if major_step < 1.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

pub fn copy_image_to_clipboard(state: &mut AppState, object_id: (u32, u16)) {
    state.ensure_core_synced();
    let Some(doc) = state.handle.as_ref().and_then(|h| h.doc()) else {
        return;
    };
    match extract_image_rgba(doc, object_id) {
        Ok((w, h, rgba)) => match arboard::Clipboard::new() {
            Ok(mut cb) => {
                let img_data = arboard::ImageData {
                    width: w as usize,
                    height: h as usize,
                    bytes: std::borrow::Cow::Owned(rgba),
                };
                if cb.set_image(img_data).is_ok() {
                    state.log(format!("Copied image ({w}×{h}) to clipboard"));
                } else {
                    state.log("Clipboard image copy failed");
                }
            }
            Err(e) => state.log(format!("Clipboard unavailable: {e}")),
        },
        Err(e) => state.log(format!("Image decode failed: {e}")),
    }
}

pub fn extract_selected_visual_image_dialog(
    state: &mut AppState,
    object_index: usize,
    mode: ImageExtractMode,
) {
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    match state
        .renderer
        .extract_visual_image(&bytes, state.active_page, object_index, mode)
    {
        Ok(ext) => {
            let suffix = match mode {
                ImageExtractMode::RawOriginal => "raw",
                ImageExtractMode::ProcessedTransparent => "transparent",
                ImageExtractMode::ProcessedWhiteBg => "whitebg",
            };
            let default_name = format!(
                "page{}_obj{}_{}.{}",
                state.active_page + 1,
                object_index,
                suffix,
                ext.extension
            );
            if let Some(dest) = rfd::FileDialog::new()
                .set_file_name(&default_name)
                .add_filter("Image", &[ext.extension, "png", "jpg"])
                .save_file()
            {
                match std::fs::write(&dest, &ext.bytes) {
                    Ok(()) => state.log(format!(
                        "Extracted {} ({}x{}, {}) to {}",
                        suffix,
                        ext.width,
                        ext.height,
                        ext.filters,
                        dest.display()
                    )),
                    Err(e) => state.log(format!("Write image failed: {e}")),
                }
            }
        }
        Err(e) => state.log(format!("Extract visual image failed: {e}")),
    }
}

pub fn copy_visual_image_to_clipboard(state: &mut AppState, object_index: usize) {
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    match state.renderer.extract_visual_image(
        &bytes,
        state.active_page,
        object_index,
        ImageExtractMode::ProcessedTransparent,
    ) {
        Ok(ext) => match image::load_from_memory(&ext.bytes) {
            Ok(dyn_img) => {
                let rgba = dyn_img.to_rgba8();
                let (w, h) = rgba.dimensions();
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_image(arboard::ImageData {
                        width: w as usize,
                        height: h as usize,
                        bytes: std::borrow::Cow::Owned(rgba.into_raw()),
                    });
                    state.log(format!("Copied visual image ({w}x{h}) to clipboard"));
                }
            }
            Err(e) => state.log(format!("Image decode failed: {e}")),
        },
        Err(e) => state.log(format!("Visual image copy failed: {e}")),
    }
}

fn preview_polygon_pts(sr: egui::Rect, kind: ShapeKind) -> Vec<egui::Pos2> {
    let c = sr.center();
    let rx = sr.width() * 0.5;
    let ry = sr.height() * 0.5;
    match kind {
        ShapeKind::Triangle => vec![
            egui::pos2(c.x, sr.top()),
            sr.right_bottom(),
            sr.left_bottom(),
        ],
        ShapeKind::Diamond => vec![
            egui::pos2(c.x, sr.top()),
            egui::pos2(sr.right(), c.y),
            egui::pos2(c.x, sr.bottom()),
            egui::pos2(sr.left(), c.y),
        ],
        ShapeKind::Pentagon | ShapeKind::Hexagon => {
            let n = if kind == ShapeKind::Pentagon { 5 } else { 6 };
            (0..n)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + (i as f32) * std::f32::consts::TAU / (n as f32);
                    egui::pos2(c.x + rx * a.cos(), c.y + ry * a.sin())
                })
                .collect()
        }
        ShapeKind::Star => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let r_scale = if i % 2 == 0 { 1.0 } else { 0.42 };
                let a = -std::f32::consts::FRAC_PI_2
                    + (i as f32) * std::f32::consts::TAU / 10.0;
                pts.push(egui::pos2(
                    c.x + rx * r_scale * a.cos(),
                    c.y + ry * r_scale * a.sin(),
                ));
            }
            pts
        }
        _ => vec![sr.left_top(), sr.right_top(), sr.right_bottom(), sr.left_bottom()],
    }
}

fn paint_layout_sibling_pages(
    state: &mut AppState,
    painter: &egui::Painter,
    avail: egui::Rect,
    active_rect: egui::Rect,
    pw_pt: f64,
    ph_pt: f64,
    px_per_pt: f64,
    zoom_pct: u32,
    accent: egui::Color32,
) -> Vec<(usize, egui::Rect, f64, f64)> {
    let total = state.page_count();
    if total <= 1 || state.doc_layout_mode == PageLayoutMode::Single {
        return Vec::new();
    }
    let dims: Vec<(f64, f64)> = (0..total)
        .map(|p| {
            state
                .rendered_page_dimensions
                .get(&p)
                .copied()
                .or_else(|| {
                    state
                        .handle
                        .as_ref()
                        .and_then(|h| h.doc())
                        .and_then(|d| page_dimensions_pt(d, p).ok())
                })
                .unwrap_or((pw_pt, ph_pt))
        })
        .collect();
    let max_w = dims
        .iter()
        .map(|(w, _)| (*w * px_per_pt) as f32)
        .fold(active_rect.width(), f32::max);
    let max_h = dims
        .iter()
        .map(|(_, h)| (*h * px_per_pt) as f32)
        .fold(active_rect.height(), f32::max);

    let gap = state.doc_grid_gap_px.clamp(4.0, 64.0);
    let cols = state.doc_grid_cols.clamp(1, 10);
    let grid_pos_of = |idx: usize| -> (usize, usize) {
        match state.doc_layout_mode {
            PageLayoutMode::Single => (0, 0),
            PageLayoutMode::Vertical => (0, idx),
            PageLayoutMode::Horizontal => (idx, 0),
            PageLayoutMode::Grid => match state.doc_grid_order {
                GridTileOrder::RowMajor => (idx % cols, idx / cols),
                GridTileOrder::ColMajor => {
                    let rows = total.div_ceil(cols).max(1);
                    (idx / rows, idx % rows)
                }
            },
        }
    };

    let active = state.active_page;
    let (ax, ay) = grid_pos_of(active);
    let active_center = active_rect.center();

    let mut out = Vec::new();
    for (p, &(pw, ph)) in dims.iter().enumerate() {
        if p == active {
            continue;
        }
        let (gx, gy) = grid_pos_of(p);
        let cell_center = active_center
            + egui::vec2(
                (gx as f32 - ax as f32) * (max_w + gap),
                (gy as f32 - ay as f32) * (max_h + gap),
            );
        let size = egui::vec2((pw * px_per_pt) as f32, (ph * px_per_pt) as f32);
        let r = egui::Rect::from_center_size(cell_center, size);
        if !avail.expand(64.0).intersects(r) {
            continue;
        }

        painter.rect_filled(r, 0.0, egui::Color32::WHITE);
        let tex_key = (state.doc_revision, p, zoom_pct);
        if let Some(tex) = state.textures.get(&tex_key) {
            let img_r = fit_rect_aspect(r, tex.resolution_vec2().x, tex.resolution_vec2().y);
            painter.image(
                tex.id(),
                img_r,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            // Always request crisp zoom-matched rendering for visible sibling pages even while showing fallback thumb!
            if let Some(bytes) = &state.cached_pdf_bytes {
                state.render_worker.submit(pede_ef_render::RenderJob {
                    key: TileCacheKey {
                        doc_revision: state.doc_revision,
                        page_index: p,
                        zoom_pct,
                        tile_rect: None,
                    },
                    is_thumbnail: false,
                    pdf_bytes: std::sync::Arc::clone(bytes),
                    zoom: state.zoom,
                });
            }
            if let Some(thumb) = state.thumb_textures.get(&(state.doc_revision, p)) {
                let img_r = fit_rect_aspect(r, thumb.resolution_vec2().x, thumb.resolution_vec2().y);
                painter.image(
                    thumb.id(),
                    img_r,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                painter.text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("Page {}", p + 1),
                    egui::FontId::proportional(12.0),
                    egui::Color32::DARK_GRAY,
                );
            }
        }
        painter.rect_stroke(
            r,
            0.0,
            egui::Stroke::new(1.0, accent.linear_multiply(0.35)),
            egui::StrokeKind::Outside,
        );
        out.push((p, r, pw, ph));
    }
    out
}

pub fn copy_text_to_clipboard(state: &mut AppState, text: &str, label: &str) {
    match arboard::Clipboard::new() {
        Ok(mut cb) => {
            if cb.set_text(text.to_string()).is_ok() {
                state.log(format!("Copied {label} to clipboard"));
            } else {
                state.log(format!("Failed to copy {label}"));
            }
        }
        Err(e) => state.log(format!("Clipboard unavailable: {e}")),
    }
}
