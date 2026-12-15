use crate::icons::{icon_button, small_icon_button, IconKind};
use crate::state::{AppState, ClipboardItemKind};
use crate::theme::to_color32;
use crate::widgets::draw_drop_overlay;
use eframe::egui;

pub fn show_clipboard_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let panel_rect = ui.available_rect_before_wrap();

    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !state.active_selected_indices().is_empty(),
                egui::Button::new("+ Copy Selection"),
            )
            .clicked()
        {
            state.copy_selection_to_clipboard();
        }
        if ui.small_button("Paste OS Clipboard").clicked() {
            match arboard::Clipboard::new() {
                Ok(mut cb) => {
                    if let Ok(img) = cb.get_image() {
                        let mut png_bytes = Vec::new();
                        if let Some(rgba) = image::RgbaImage::from_raw(
                            img.width as u32,
                            img.height as u32,
                            img.bytes.into_owned(),
                        ) {
                            let dyn_im = image::DynamicImage::ImageRgba8(rgba);
                            let mut cur = std::io::Cursor::new(&mut png_bytes);
                            if dyn_im.write_to(&mut cur, image::ImageFormat::Png).is_ok() {
                                state.add_external_image_to_clipboard(
                                    png_bytes,
                                    format!("OS Clipboard {}x{}", img.width, img.height),
                                );
                            }
                        }
                    } else if let Ok(txt) = cb.get_text() {
                        if !txt.trim().is_empty() {
                            state.add_external_text_to_clipboard(txt);
                        }
                    }
                }
                Err(e) => state.log(format!("OS clipboard unavailable: {e}")),
            }
        }
        if !state.clipboard_items.is_empty() && ui.small_button("Clear").clicked() {
            state.clipboard_items.clear();
            state.active_clipboard_id = None;
        }
    });
    ui.small("Drag any item onto the Document canvas, click Place, or drop files/images here.");
    ui.separator();

    let mut place_id: Option<u64> = None;
    let mut remove_id: Option<u64> = None;
    let items = state.clipboard_items.clone();

    if items.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label("Clipboard is empty.\nSelect PDF objects and press Ctrl+C,\nor drop external files/images here.");
        });
    } else {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for item in &items {
                let is_active = state.active_clipboard_id == Some(item.id);
                let fill = if is_active {
                    accent.linear_multiply(0.18)
                } else {
                    to_color32(&state.theme.active.colors.panel_bg)
                };
                let stroke = if is_active {
                    egui::Stroke::new(1.8, accent)
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke
                };
                let card_resp = egui::Frame::NONE
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let label_rt = if is_active {
                                egui::RichText::new(&item.label).strong().color(accent)
                            } else {
                                egui::RichText::new(&item.label).strong()
                            };
                            let drag_lbl = ui.add(
                                egui::Label::new(label_rt).sense(egui::Sense::click_and_drag()),
                            );
                            if drag_lbl.clicked() {
                                state.active_clipboard_id = Some(item.id);
                            }
                            if drag_lbl.drag_started() {
                                state.active_clipboard_id = Some(item.id);
                                state.dragging_clipboard_id = Some(item.id);
                            }
                            let _ = drag_lbl.on_hover_text("Drag onto canvas or click to select");

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if icon_button(ui, IconKind::Trash, 20.0, false, accent, "Remove item").clicked() {
                                    remove_id = Some(item.id);
                                }
                                if ui
                                    .add_enabled(state.handle.is_some(), egui::Button::new("Place").small())
                                    .clicked()
                                {
                                    place_id = Some(item.id);
                                }
                                if is_active {
                                    ui.colored_label(accent, egui::RichText::new("ACTIVE").small().strong());
                                }
                            });
                        });

                        let sub = match &item.kind {
                            ClipboardItemKind::PdfObjects {
                                object_indices,
                                width_pt,
                                height_pt,
                                preview_text,
                                ..
                            } => {
                                if let Some(pt) = preview_text {
                                    format!(
                                        "{} obj(s) | {:.0}x{:.0}pt | \"{}\"",
                                        object_indices.len(),
                                        width_pt,
                                        height_pt,
                                        pt.chars().take(42).collect::<String>()
                                    )
                                } else {
                                    format!(
                                        "{} PDF object(s) | {:.0}x{:.0}pt",
                                        object_indices.len(),
                                        width_pt,
                                        height_pt
                                    )
                                }
                            }
                            ClipboardItemKind::ExternalImage {
                                width_px,
                                height_px,
                                ..
                            } => format!("External Image | {width_px}x{height_px} px"),
                            ClipboardItemKind::ExternalText { text } => {
                                format!("Text ({} chars)", text.chars().count())
                            }
                        };
                        ui.small(sub);
                    });
                let bg_sense = ui.interact(
                    card_resp.response.rect,
                    ui.scope_id().with(("cb_card", item.id)),
                    egui::Sense::click_and_drag(),
                );
                if bg_sense.clicked() {
                    state.active_clipboard_id = Some(item.id);
                }
                if bg_sense.drag_started() {
                    state.active_clipboard_id = Some(item.id);
                    state.dragging_clipboard_id = Some(item.id);
                }
                ui.add_space(4.0);
            }
        });
    }

    if let Some(pid) = place_id {
        state.active_clipboard_id = Some(pid);
        state.paste_clipboard_item(pid, Some((100.0, 460.0)));
    }
    if let Some(rid) = remove_id {
        state.clipboard_items.retain(|c| c.id != rid);
        if state.active_clipboard_id == Some(rid) {
            state.active_clipboard_id = state.clipboard_items.first().map(|c| c.id);
        }
    }

    let hovered_os = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let ptr_over = ui
        .ctx()
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| panel_rect.contains(p));
    if hovered_os && ptr_over {
        draw_drop_overlay(
            ui,
            panel_rect.shrink(4.0),
            accent,
            "Drop into Clipboard",
            "Images & text snippets become reusable objects",
        );
    }
}

pub fn show_history_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let undo_labels: Vec<String> = state.history.undo_labels().iter().map(|s| (*s).to_owned()).collect();
    let redo_labels: Vec<String> = state.history.redo_labels().iter().map(|s| (*s).to_owned()).collect();

    ui.horizontal(|ui| {
        if ui
            .add_enabled_ui(!undo_labels.is_empty(), |ui| {
                small_icon_button(ui, IconKind::Undo, "Undo", false, accent, "Undo last edit")
            })
            .inner
            .clicked()
        {
            state.undo();
        }
        if ui
            .add_enabled_ui(!redo_labels.is_empty(), |ui| {
                small_icon_button(ui, IconKind::Redo, "Redo", false, accent, "Redo edit")
            })
            .inner
            .clicked()
        {
            state.redo();
        }
        ui.small(format!(
            "{} undo | {} redo",
            undo_labels.len(),
            redo_labels.len()
        ));
    });
    ui.small("Click any state to jump directly along the edit timeline.");
    ui.separator();

    if state.handle.is_none() {
        ui.label("No document open.");
        return;
    }

    let cur_len = undo_labels.len();
    let mut jump_target: Option<usize> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        // Step 0: Initial opened/created document state
        let is_cur0 = cur_len == 0;
        ui.horizontal(|ui| {
            if is_cur0 {
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                crate::icons::draw_icon(ui.painter(), r, IconKind::Dot, accent);
            }
            let lbl0 = if is_cur0 {
                "Initial Document State (Current)"
            } else {
                "0. Initial Document State"
            };
            if ui.selectable_label(is_cur0, lbl0).clicked() && !is_cur0 {
                jump_target = Some(0);
            }
        });

        // Undo stack entries (oldest step 1 ..= cur_len)
        for (i, label) in undo_labels.iter().enumerate() {
            let step_idx = i + 1;
            let is_current = step_idx == cur_len;
            ui.horizontal(|ui| {
                if is_current {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    crate::icons::draw_icon(ui.painter(), r, IconKind::Dot, accent);
                }
                let text = if is_current {
                    format!("{step_idx}. {label} (Current)")
                } else {
                    format!("{step_idx}. {label}")
                };
                let rt = if is_current {
                    egui::RichText::new(text).strong().color(accent)
                } else {
                    egui::RichText::new(text)
                };
                if ui.selectable_label(is_current, rt).clicked() && !is_current {
                    jump_target = Some(step_idx);
                }
            });
        }

        // Redo stack entries (top of redo_stack is the very next redo!)
        for (offset, label) in redo_labels.iter().rev().enumerate() {
            let future_step = cur_len + offset + 1;
            let rt = egui::RichText::new(format!("  {future_step}. {label} (Undone)"))
                .color(ui.visuals().weak_text_color());
            if ui.selectable_label(false, rt).clicked() {
                jump_target = Some(future_step);
            }
        }
    });

    if let Some(target) = jump_target {
        state.jump_history_to(target);
    }
}
