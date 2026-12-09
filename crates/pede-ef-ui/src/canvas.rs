use crate::branding::show_small_logotype;
use crate::state::{ActiveTool, AppState, CopiedTextStyle, HandleDragState, SelectMode, SelectSimilarMode, TransformHandleKind};
use crate::theme::to_color32;
use crate::widgets::draw_drop_overlay;
use eframe::egui;
use pede_ef_core::ops::images::{add_image_to_page, extract_image_rgba, ImagePlacement};
use pede_ef_core::ops::links::{add_link, LinkTarget};
use pede_ef_core::ops::page_dimensions_pt;
use pede_ef_core::ops::sign::{add_signature, SignatureAppearance, SignatureOptions};
use pede_ef_core::ops::text::{add_text_box, TextAlign, TextBoxSpec};
use pede_ef_core::ops::vectors::export_vector_to_svg;
use pede_ef_render::{
    AlignEdge, LayerOrderOp, ObjectStyleUpdate, ObjectTransform, ShapeKind, ShapeSpec,
    TileCacheKey, VisualObjectKind, VisualPageObject,
};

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

pub fn apply_object_transform(state: &mut AppState, transform: ObjectTransform, label: &str) {
    let indices = state.active_selected_indices();
    if indices.is_empty() {
        return;
    }
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    match state
        .renderer
        .transform_page_objects(&bytes, state.active_page, &indices, transform.clone())
    {
        Ok(new_bytes) => {
            if matches!(transform, ObjectTransform::Delete) {
                state.clear_transient_selection();
            }
            state.apply_pdfium_mutation(label, new_bytes);
        }
        Err(e) => state.log(format!("Transform failed ({label}): {e}")),
    }
}

pub fn apply_style_to_selection(state: &mut AppState, style: &ObjectStyleUpdate, label: &str) {
    let indices = state.active_selected_indices();
    if indices.is_empty() {
        return;
    }
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    match state
        .renderer
        .set_objects_style(&bytes, state.active_page, &indices, style)
    {
        Ok(new_bytes) => state.apply_pdfium_mutation(label, new_bytes),
        Err(e) => state.log(format!("Style update failed: {e}")),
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
                    ui.label("Open a PDF (Ctrl+O), drop any PDF / .pedeef / image here, or create a blank PDF.");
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

        let avail = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(avail, egui::Sense::click_and_drag());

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
                    ShapeKind::Ellipse => {
                        if state.shape_fill_enabled {
                            painter.circle_filled(sr.center(), sr.width().min(sr.height()) * 0.5, fc);
                        }
                        if state.shape_stroke_enabled {
                            painter.circle_stroke(sr.center(), sr.width().min(sr.height()) * 0.5, egui::Stroke::new(state.shape_stroke_width, sc));
                        }
                    }
                    ShapeKind::Line | ShapeKind::Arrow => {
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

        // Primary drag interaction: Handles -> Marquee/Lasso (from dark-grey canvas margin OR paper) / Object Drag -> Shape Draw
        let alt_down = ui.ctx().input(|i| i.modifiers.alt);
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos().or(latest_pos) {
                let start_pos = press_origin.filter(|p| avail.contains(*p)).unwrap_or(pos);
                let curr_pos = latest_pos.unwrap_or(pos);
                if matches!(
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
                }
            }
        }

        if response.drag_stopped() {
            if let Some(hd) = state.handle_drag.take() {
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
                    for o in &state.visual_layout.objects {
                        if is_page_background_obj(o, pw_pt, ph_pt) {
                            continue;
                        }
                        let or = pdf_to_screen(o.x_pt, o.y_pt, o.width_pt, o.height_pt);
                        if mr.intersects(or) {
                            state.selected_visual_objects.insert(o.object_index);
                            state.selected_visual_object_index = Some(o.object_index);
                        }
                    }
                    if !state.selected_visual_objects.is_empty() {
                        state.active_tool = ActiveTool::Select;
                    }
                    state.log(format!(
                        "Box selected {} object(s)",
                        state.selected_visual_objects.len()
                    ));
                }
            } else if !state.lasso_points_screen.is_empty() {
                let poly = std::mem::take(&mut state.lasso_points_screen);
                if poly.len() >= 3 {
                    if !shift_down {
                        state.clear_transient_selection();
                    }
                    for o in &state.visual_layout.objects {
                        if is_page_background_obj(o, pw_pt, ph_pt) {
                            continue;
                        }
                        let or = pdf_to_screen(o.x_pt, o.y_pt, o.width_pt, o.height_pt);
                        if object_hits_lasso(or, &poly) {
                            state.selected_visual_objects.insert(o.object_index);
                            state.selected_visual_object_index = Some(o.object_index);
                        }
                    }
                    if !state.selected_visual_objects.is_empty() {
                        state.active_tool = ActiveTool::Select;
                    }
                    state.log(format!(
                        "Lasso selected {} object(s)",
                        state.selected_visual_objects.len()
                    ));
                }
            } else if let (Some((sx, sy)), Some((cx, cy))) = (
                state.shape_draw_start_pdf.take(),
                state.shape_draw_curr_pdf.take(),
            ) {
                let (x_pt, y_pt, w_pt, h_pt) = match state.active_shape_kind {
                    ShapeKind::Line | ShapeKind::Arrow => (sx, sy, cx - sx, cy - sy),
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
        if response.double_clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if page_rect.contains(pos) {
                    if let Some(hit) =
                        hit_test_visual_object(state, pw_pt, ph_pt, pos, &pdf_to_screen).cloned()
                    {
                        select_visual_object(state, &hit, true);
                    }
                }
            }
        } else if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if page_rect.contains(pos) {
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
                } else if !shift_down {
                    state.clear_transient_selection();
                }
            }
        }

        // Accept drop from Clipboard Tab or OS Files onto canvas with instant drop overlay
        let hovered_os_file = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        if pointer_in_canvas && (state.dragging_clipboard_id.is_some() || hovered_os_file) {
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

        show_inline_text_editor(ui.ctx(), state, avail, &pdf_to_screen);
    });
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

    if let Some(ii) = state.selected_image_idx {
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
                            if ui.small_button("×").clicked() {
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
        || state.show_watermark_modal;

    if !any_modal_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.handle_drag = None;
        state.drag_start_pdf = None;
        state.drag_delta_pt = (0.0, 0.0);
        state.marquee_start_screen = None;
        state.marquee_curr_screen = None;
        state.lasso_points_screen.clear();
        state.shape_draw_start_pdf = None;
        state.shape_draw_curr_pdf = None;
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
        if ctx.input(|i| i.key_pressed(egui::Key::C)) {
            state.copy_selection_to_clipboard();
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::V)) {
            if let Some(cid) = state.active_clipboard_id {
                state.paste_clipboard_item(cid, None);
            }
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::D)) {
            state.duplicate_selection();
            return;
        }
    }

    // Figma alignment shortcuts: Alt + W/A/S/D/H/V
    if alt && !ctrl {
        if ctx.input(|i| i.key_pressed(egui::Key::A)) {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Left), "Align Left (Alt+A)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::D)) {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Right), "Align Right (Alt+D)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::W)) {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Top), "Align Top (Alt+W)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::S)) {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::Bottom), "Align Bottom (Alt+S)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::H)) {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::CenterH), "Align Center H (Alt+H)");
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::V)) {
            apply_object_transform(state, ObjectTransform::Align(AlignEdge::CenterV), "Align Center V (Alt+V)");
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
        } else if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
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
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        let res = add_image_to_page(
                            doc,
                            page,
                            &img_bytes,
                            ImagePlacement {
                                x_pt: pdf_x - 60.0,
                                y_pt: pdf_y - 45.0,
                                width_pt: 120.0,
                                height_pt: 90.0,
                                rotation_deg: 0.0,
                            },
                        );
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
            if !state.link_uri_draft.trim().is_empty() {
                let before = state.snapshot_before_mutation();
                let page = state.active_page;
                let uri = state.link_uri_draft.clone();
                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                    if add_link(
                        doc,
                        page,
                        [pdf_x, pdf_y, pdf_x + 140.0, pdf_y + 20.0],
                        LinkTarget::Uri(uri.clone()),
                    )
                    .is_ok()
                    {
                        state.commit_mutation(format!("Added link {uri}"), before);
                        state.active_tool = ActiveTool::Select;
                    }
                }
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
        ActiveTool::Pan => {}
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
