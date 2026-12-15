use crate::canvas::{apply_layer_order_action, apply_object_transform};
use crate::icons::{icon_button, small_icon_button, IconKind};
use crate::state::AppState;
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_render::{LayerOrderOp, ObjectTransform, VisualObjectKind};

pub fn show_layers_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("Open a PDF to inspect & arrange page layers.");
        return;
    }

    let accent = to_color32(&state.theme.active.colors.accent);
    let pw = state.visual_layout.width_pt;
    let ph = state.visual_layout.height_pt;
    let has_sel = !state.active_selected_indices().is_empty();

    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled_ui(has_sel, |ui| {
                small_icon_button(ui, IconKind::BringFront, "Front (])", false, accent, "Bring selection to front (])")
            })
            .inner
            .clicked()
        {
            apply_layer_order_action(state, LayerOrderOp::BringToFront, "Bring to Front (])");
        }
        if ui
            .add_enabled_ui(has_sel, |ui| {
                small_icon_button(ui, IconKind::ArrowUp, "Fwd (Ctrl+])", false, accent, "Bring selection forward (Ctrl+])")
            })
            .inner
            .clicked()
        {
            apply_layer_order_action(state, LayerOrderOp::BringForward, "Bring Forward (Ctrl+])");
        }
        if ui
            .add_enabled_ui(has_sel, |ui| {
                small_icon_button(ui, IconKind::ArrowDown, "Back (Ctrl+[)", false, accent, "Send selection backward (Ctrl+[)")
            })
            .inner
            .clicked()
        {
            apply_layer_order_action(state, LayerOrderOp::SendBackward, "Send Backward (Ctrl+[)");
        }
        if ui
            .add_enabled_ui(has_sel, |ui| {
                small_icon_button(ui, IconKind::SendBack, "Bottom ([)", false, accent, "Send selection to back ([)")
            })
            .inner
            .clicked()
        {
            apply_layer_order_action(state, LayerOrderOp::SendToBack, "Send to Back ([)");
        }
        ui.checkbox(&mut state.layers_hide_background, "Hide bg")
            .on_hover_text("Hide full-page background rectangle fills");
    });

    ui.small("Top = frontmost Z-order. Drag rows to reorder; edit X/Y directly in pt.");
    ui.separator();

    let objects: Vec<_> = state
        .visual_layout
        .objects
        .iter()
        .rev()
        .filter(|o| {
            if !state.layers_hide_background {
                return true;
            }
            !(o.kind == VisualObjectKind::Path
                && pw > 1.0
                && ph > 1.0
                && o.width_pt >= pw * 0.90
                && o.height_pt >= ph * 0.90)
        })
        .cloned()
        .collect();

    if objects.is_empty() {
        ui.label("No objects on this page.");
        return;
    }

    let (pointer_pos, any_released, shift_down) = ui.ctx().input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.any_released(),
            i.modifiers.shift,
        )
    });

    let mut pending_move: Option<(usize, usize)> = None;
    let mut pending_xy: Option<(usize, f64, f64)> = None;
    let mut ctx_action: Option<(usize, LayerCtxAction)> = None;

    egui::ScrollArea::vertical()
        .id_salt("layers_list_scroll")
        .show(ui, |ui| {
            for obj in &objects {
                let idx = obj.object_index;
                let is_sel = state.selected_visual_objects.contains(&idx)
                    || state.selected_visual_object_index == Some(idx);

                let tag = match obj.kind {
                    VisualObjectKind::Text => "[T]",
                    VisualObjectKind::Image => "[Img]",
                    VisualObjectKind::Path => "[Vec]",
                    VisualObjectKind::Form => "[Frm]",
                };
                let label = match obj.kind {
                    VisualObjectKind::Text => {
                        let s = obj
                            .text
                            .as_deref()
                            .unwrap_or("Text")
                            .trim()
                            .chars()
                            .take(20)
                            .collect::<String>();
                        if s.is_empty() {
                            format!("#{idx} Text")
                        } else {
                            format!("#{idx} {s}")
                        }
                    }
                    _ => format!("#{idx} {:.0}×{:.0}", obj.width_pt, obj.height_pt),
                };

                let frame_fill = if is_sel {
                    accent.linear_multiply(0.18)
                } else {
                    egui::Color32::TRANSPARENT
                };
                let frame_stroke = if is_sel {
                    egui::Stroke::new(1.0, accent)
                } else {
                    egui::Stroke::NONE
                };

                let row_resp = egui::Frame::NONE
                    .fill(frame_fill)
                    .stroke(frame_stroke)
                    .corner_radius(egui::CornerRadius::same(3))
                    .inner_margin(egui::Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (grip_rect, handle_resp) =
                                ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click_and_drag());
                            crate::icons::draw_icon(
                                ui.painter(),
                                grip_rect,
                                IconKind::Grip,
                                if is_sel {
                                    accent
                                } else {
                                    ui.visuals().weak_text_color()
                                },
                            );
                            let tag_lbl = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(tag)
                                        .monospace()
                                        .color(if is_sel {
                                            accent
                                        } else {
                                            ui.visuals().weak_text_color()
                                        }),
                                )
                                .sense(egui::Sense::click_and_drag()),
                            );
                            if handle_resp.drag_started_by(egui::PointerButton::Primary)
                                || tag_lbl.drag_started_by(egui::PointerButton::Primary)
                            {
                                state.dragging_layer_obj_idx = Some(idx);
                            }

                            let lbl_resp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&label).color(if is_sel {
                                        accent
                                    } else {
                                        ui.visuals().text_color()
                                    }),
                                )
                                .sense(egui::Sense::click_and_drag()),
                            );
                            if lbl_resp.drag_started_by(egui::PointerButton::Primary) {
                                state.dragging_layer_obj_idx = Some(idx);
                            }
                            if handle_resp.clicked() || lbl_resp.clicked() {
                                if shift_down {
                                    state.toggle_visual_selection(idx);
                                } else {
                                    state.set_single_visual_selection(Some(idx));
                                }
                            }
                            if lbl_resp.double_clicked() && obj.kind == VisualObjectKind::Text {
                                state.set_single_visual_selection(Some(idx));
                                state.edit_text_buffer = obj.text.clone().unwrap_or_default();
                                state.inline_edit_active = true;
                                state.inline_edit_request_focus = true;
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let mut ny = obj.y_pt;
                                let mut nx = obj.x_pt;
                                let ry = ui.add(
                                    egui::DragValue::new(&mut ny)
                                        .speed(1.0)
                                        .prefix("Y:")
                                        .max_decimals(1),
                                );
                                let rx = ui.add(
                                    egui::DragValue::new(&mut nx)
                                        .speed(1.0)
                                        .prefix("X:")
                                        .max_decimals(1),
                                );
                                if rx.changed() || ry.changed() {
                                    pending_xy = Some((idx, nx - obj.x_pt, ny - obj.y_pt));
                                }
                            });
                        });
                    });

                if let (Some(drag_idx), Some(pos)) = (state.dragging_layer_obj_idx, pointer_pos) {
                    if drag_idx != idx && row_resp.response.rect.contains(pos) {
                        let above = pos.y < row_resp.response.rect.center().y;
                        let line_y = if above {
                            row_resp.response.rect.top()
                        } else {
                            row_resp.response.rect.bottom()
                        };
                        ui.painter().line_segment(
                            [
                                egui::pos2(row_resp.response.rect.left(), line_y),
                                egui::pos2(row_resp.response.rect.right(), line_y),
                            ],
                            egui::Stroke::new(2.0, accent),
                        );
                        if any_released {
                            // List is displayed in reverse Z-order: dropping above a target places
                            // the dragged item immediately above it (higher Z index).
                            let target_z = if above { idx } else { idx.saturating_sub(1) };
                            pending_move = Some((drag_idx, target_z));
                        }
                    }
                }

                row_resp.response.context_menu(|ui| {
                    if ui.button("Bring to Front (])").clicked() {
                        ctx_action = Some((idx, LayerCtxAction::Order(LayerOrderOp::BringToFront)));
                        ui.close();
                    }
                    if ui.button("Bring Forward (Ctrl+])").clicked() {
                        ctx_action = Some((idx, LayerCtxAction::Order(LayerOrderOp::BringForward)));
                        ui.close();
                    }
                    if ui.button("Send Backward (Ctrl+[)").clicked() {
                        ctx_action = Some((idx, LayerCtxAction::Order(LayerOrderOp::SendBackward)));
                        ui.close();
                    }
                    if ui.button("Send to Back ([)").clicked() {
                        ctx_action = Some((idx, LayerCtxAction::Order(LayerOrderOp::SendToBack)));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Duplicate (Ctrl+D)").clicked() {
                        ctx_action = Some((idx, LayerCtxAction::Duplicate));
                        ui.close();
                    }
                    if ui.button("Delete (Del)").clicked() {
                        ctx_action = Some((idx, LayerCtxAction::Delete));
                        ui.close();
                    }
                });
            }
        });

    if any_released {
        state.dragging_layer_obj_idx = None;
    }

    if let Some((drag_idx, target_z)) = pending_move {
        state.set_single_visual_selection(Some(drag_idx));
        apply_layer_order_action(
            state,
            LayerOrderOp::MoveToIndex(target_z),
            &format!("Moved layer #{drag_idx} -> #{target_z}"),
        );
    }

    if let Some((idx, dx, dy)) = pending_xy {
        state.set_single_visual_selection(Some(idx));
        apply_object_transform(
            state,
            ObjectTransform::Translate {
                dx_pt: dx,
                dy_pt: dy,
            },
            &format!("Moved layer #{idx} to new X/Y"),
        );
    }

    if let Some((idx, act)) = ctx_action {
        if !state.selected_visual_objects.contains(&idx) {
            state.set_single_visual_selection(Some(idx));
        }
        match act {
            LayerCtxAction::Order(op) => apply_layer_order_action(state, op, "Reordered layer"),
            LayerCtxAction::Duplicate => state.duplicate_selection(),
            LayerCtxAction::Delete => {
                apply_object_transform(state, ObjectTransform::Delete, "Deleted layer")
            }
        }
    }

    let _ = (icon_button, IconKind::Layers);
}

enum LayerCtxAction {
    Order(LayerOrderOp),
    Duplicate,
    Delete,
}
