use crate::icons::{icon_button, small_icon_button, tool_button, IconKind};
use crate::state::{AppState, MergeEntry, MergeEntrySource, PaperUnit};
use crate::theme::to_color32;
use crate::widgets::draw_drop_overlay;
use eframe::egui;
use pede_ef_core::ops::export::save_document_to_bytes;
use pede_ef_core::ops::images::insert_images_as_pages;
use pede_ef_core::ops::merge::{merge_pdfs, MergeInput, MergeSourceSpec};
use pede_ef_core::ops::pages::{
    delete_pages, extract_pages, reorder_pages, resize_pages, rotate_pages, set_orientation,
    Orientation, PaperSize, ResizeMode,
};
use pede_ef_core::PdfDocumentHandle;
use pede_ef_render::{PageImageFormat, TileCacheKey};
use std::path::PathBuf;

pub fn show_pages_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let total = state.page_count();
    let accent = to_color32(&state.theme.active.colors.accent);
    let panel_rect = ui.available_rect_before_wrap();

    if total == 0 {
        ui.label("No document open.");
        if ui.button("Combine PDFs & Images...").clicked() {
            state.show_merge_modal = true;
        }
        return;
    }

    // Page action bar
    ui.horizontal_wrapped(|ui| {
        if icon_button(ui, IconKind::RotateCW, 24.0, false, accent, "Rotate selected pages +90°").clicked() {
            let pages: Vec<usize> = selected_or_active(state);
            let before = state.snapshot_before_mutation();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if rotate_pages(doc, &pages, 90).is_ok() {
                    state.commit_mutation(format!("Rotated {} page(s)", pages.len()), before);
                }
            }
        }
        if icon_button(ui, IconKind::Portrait, 24.0, false, accent, "Set Portrait orientation").clicked() {
            let pages = selected_or_active(state);
            let before = state.snapshot_before_mutation();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if set_orientation(doc, &pages, Orientation::Portrait).is_ok() {
                    state.commit_mutation("Set Portrait orientation", before);
                }
            }
        }
        if icon_button(ui, IconKind::Landscape, 24.0, false, accent, "Set Landscape orientation").clicked() {
            let pages = selected_or_active(state);
            let before = state.snapshot_before_mutation();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if set_orientation(doc, &pages, Orientation::Landscape).is_ok() {
                    state.commit_mutation("Set Landscape orientation", before);
                }
            }
        }
        if ui.small_button("Up").on_hover_text("Move active page up").clicked() && state.active_page > 0 {
            move_single_page(state, state.active_page, state.active_page - 1);
        }
        if ui.small_button("Down").on_hover_text("Move active page down").clicked()
            && state.active_page + 1 < total
        {
            move_single_page(state, state.active_page, state.active_page + 1);
        }
        if ui.small_button("Dup").on_hover_text("Duplicate selected page(s)").clicked() {
            duplicate_selected_pages(state);
        }
        if total > 1 && icon_button(ui, IconKind::Trash, 24.0, false, accent, "Delete selected page(s)").clicked() {
            delete_selected_pages(state);
        }
    });

    // Paper size controls + Extract + Images as Pages + Combine
    ui.horizontal_wrapped(|ui| {
        let label = match state.target_paper {
            PaperSize::A4 => "A4",
            PaperSize::A3 => "A3",
            PaperSize::A5 => "A5",
            PaperSize::Letter => "Letter",
            PaperSize::Legal => "Legal",
            PaperSize::Tabloid => "Tabloid",
            PaperSize::Custom { .. } => "Custom",
        };
        egui::ComboBox::from_id_salt("paper_size_combo")
            .selected_text(label)
            .width(74.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.target_paper, PaperSize::A4, "A4");
                ui.selectable_value(&mut state.target_paper, PaperSize::Letter, "Letter");
                ui.selectable_value(&mut state.target_paper, PaperSize::Legal, "Legal");
                ui.selectable_value(&mut state.target_paper, PaperSize::A3, "A3");
                ui.selectable_value(&mut state.target_paper, PaperSize::A5, "A5");
                ui.selectable_value(&mut state.target_paper, PaperSize::Tabloid, "Tabloid");
                ui.selectable_value(
                    &mut state.target_paper,
                    PaperSize::Custom {
                        width_pt: state.custom_paper_w,
                        height_pt: state.custom_paper_h,
                    },
                    "Custom",
                );
            });
        if ui.small_button("Apply Size").clicked() {
            let pages = selected_or_active(state);
            let sz = state.target_paper;
            let mode = state.page_resize_mode;
            let before = state.snapshot_before_mutation();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if resize_pages(doc, &pages, sz, mode).is_ok() {
                    state.commit_mutation("Resized selected page(s)", before);
                }
            }
        }
        if ui.small_button("+Img Pages").clicked() {
            insert_image_pages_dialog(state, state.active_page + 1);
        }
        if tool_button(
            ui,
            IconKind::Combine,
            "Combine",
            false,
            accent,
            "Combine / merge open tabs, PDF files, and images",
        )
        .clicked()
        {
            state.show_merge_modal = true;
            if state.merge_entries.is_empty() {
                if let Some(slot) = state.tabs.get(state.active_tab_idx) {
                    state.merge_entries.push(MergeEntry {
                        source: MergeEntrySource::OpenTab(slot.id),
                        display_name: slot.title.clone(),
                        pages_spec: String::new(),
                    });
                }
            }
        }
    });

    if matches!(state.target_paper, PaperSize::Custom { .. }) {
        let unit = state.custom_paper_unit;
        let mut w_val = unit.from_pt(state.custom_paper_w);
        let mut h_val = unit.from_pt(state.custom_paper_h);
        let mut dim_changed = false;
        egui::Frame::NONE
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .inner_margin(4.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.small("Custom W:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut w_val)
                                .speed(1.0)
                                .range(unit.from_pt(36.0)..=unit.from_pt(14400.0)),
                        )
                        .changed()
                    {
                        dim_changed = true;
                    }
                    ui.small("H:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut h_val)
                                .speed(1.0)
                                .range(unit.from_pt(36.0)..=unit.from_pt(14400.0)),
                        )
                        .changed()
                    {
                        dim_changed = true;
                    }
                    egui::ComboBox::from_id_salt("custom_paper_unit_combo")
                        .selected_text(unit.label())
                        .width(46.0)
                        .show_ui(ui, |ui| {
                            for u in PaperUnit::ALL {
                                ui.selectable_value(&mut state.custom_paper_unit, u, u.label());
                            }
                        });
                    if small_icon_button(ui, IconKind::Swap, "Swap", false, accent, "Swap width and height").clicked() {
                        std::mem::swap(&mut state.custom_paper_w, &mut state.custom_paper_h);
                        w_val = state.custom_paper_unit.from_pt(state.custom_paper_w);
                        h_val = state.custom_paper_unit.from_pt(state.custom_paper_h);
                        state.target_paper = PaperSize::Custom {
                            width_pt: state.custom_paper_w,
                            height_pt: state.custom_paper_h,
                        };
                    }
                    if ui.small_button("From Page").on_hover_text("Load dimensions from active page").clicked() {
                        if let Some(s) = state.handle.as_ref().and_then(|h| h.pages.get(state.active_page)) {
                            let pw = (s.media_box[2] - s.media_box[0]).abs().max(36.0);
                            let ph = (s.media_box[3] - s.media_box[1]).abs().max(36.0);
                            state.custom_paper_w = pw;
                            state.custom_paper_h = ph;
                            state.target_paper = PaperSize::Custom {
                                width_pt: pw,
                                height_pt: ph,
                            };
                        }
                    }
                    let mode_lbl = match state.page_resize_mode {
                        ResizeMode::Fit => "Fit",
                        ResizeMode::FillCrop => "FillCrop",
                        ResizeMode::Stretch => "Stretch",
                        ResizeMode::CenterKeepScale => "Center",
                    };
                    egui::ComboBox::from_id_salt("resize_mode_combo")
                        .selected_text(mode_lbl)
                        .width(78.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.page_resize_mode, ResizeMode::Fit, "Fit");
                            ui.selectable_value(&mut state.page_resize_mode, ResizeMode::FillCrop, "FillCrop");
                            ui.selectable_value(&mut state.page_resize_mode, ResizeMode::Stretch, "Stretch");
                            ui.selectable_value(&mut state.page_resize_mode, ResizeMode::CenterKeepScale, "CenterKeepScale");
                        });
                });
            });
        if dim_changed {
            state.custom_paper_w = unit.to_pt(w_val).clamp(36.0, 14400.0);
            state.custom_paper_h = unit.to_pt(h_val).clamp(36.0, 14400.0);
            state.target_paper = PaperSize::Custom {
                width_pt: state.custom_paper_w,
                height_pt: state.custom_paper_h,
            };
        }
    }

    ui.small("Tip: Drag pages to reorder | Right-click for page actions | Drop images here.");
    ui.separator();

    // Virtualized full-width page cards with drag-to-reorder + right-click menu
    let card_h = 112.0;
    let row_height = card_h + 6.0;
    let (pointer_pos, any_released) =
        ui.ctx().input(|i| (i.pointer.hover_pos(), i.pointer.any_released()));

    let mut pending_reorder: Option<(usize, usize)> = None;
    let mut ctx_action: Option<PageCtxAction> = None;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, row_height, total, |ui, row_range| {
            let mut next_page = None;
            let card_w = (ui.available_width() - 4.0).max(160.0);
            for idx in row_range {
                let is_active = state.active_page == idx;
                let is_sel = state.selected_pages.contains(&idx);
                let is_drag_src = state.dragging_page_idx == Some(idx);
                let summary = state
                    .handle
                    .as_ref()
                    .and_then(|h| h.pages.get(idx))
                    .cloned();

                let page_rev = state.page_revision(idx);
                let thumb_key = (page_rev, idx);
                if !state.thumb_textures.contains_key(&thumb_key) {
                    if let Some(bytes) = &state.cached_pdf_bytes {
                        state.render_worker.submit(pede_ef_render::RenderJob {
                            key: TileCacheKey {
                                doc_revision: page_rev,
                                page_index: idx,
                                zoom_pct: 25,
                                tile_rect: None,
                            },
                            is_thumbnail: true,
                            pdf_bytes: std::sync::Arc::clone(bytes),
                            zoom: 0.25,
                        });
                    }
                }

                let (card_rect, card_resp) =
                    ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::click_and_drag());

                if card_resp.drag_started_by(egui::PointerButton::Primary) {
                    state.dragging_page_idx = Some(idx);
                }

                if card_resp.secondary_clicked() && !state.selected_pages.contains(&idx) {
                    state.selected_pages.clear();
                    state.selected_pages.insert(idx);
                    next_page = Some(idx);
                }

                if card_resp.clicked() {
                    let (ctrl, shift) = ui.ctx().input(|i| (i.modifiers.ctrl, i.modifiers.shift));
                    if shift {
                        let a = state.active_page.min(idx);
                        let b = state.active_page.max(idx);
                        for p in a..=b {
                            state.selected_pages.insert(p);
                        }
                    } else if ctrl {
                        if state.selected_pages.contains(&idx) && state.selected_pages.len() > 1 {
                            state.selected_pages.remove(&idx);
                        } else {
                            state.selected_pages.insert(idx);
                        }
                    } else {
                        state.selected_pages.clear();
                        state.selected_pages.insert(idx);
                    }
                    next_page = Some(idx);
                }

                let bg_fill = if is_drag_src {
                    accent.linear_multiply(0.08)
                } else if is_active {
                    accent.linear_multiply(0.18)
                } else if is_sel {
                    accent.linear_multiply(0.10)
                } else if card_resp.hovered() {
                    ui.visuals().widgets.hovered.bg_fill
                } else {
                    to_color32(&state.theme.active.colors.panel_bg)
                };
                let frame_stroke = if is_active {
                    egui::Stroke::new(2.0, accent)
                } else if is_sel {
                    egui::Stroke::new(1.5, accent.linear_multiply(0.7))
                } else if card_resp.hovered() {
                    egui::Stroke::new(1.0, ui.visuals().widgets.hovered.bg_stroke.color)
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke
                };

                ui.painter().rect(
                    card_rect,
                    egui::CornerRadius::same(4),
                    bg_fill,
                    frame_stroke,
                    egui::StrokeKind::Inside,
                );

                // Insertion indicator line when dragging a page card over this slot
                if let (Some(drag_from), Some(pos)) = (state.dragging_page_idx, pointer_pos) {
                    if drag_from != idx && card_rect.contains(pos) {
                        let after = pos.y > card_rect.center().y;
                        let line_y = if after { card_rect.bottom() + 1.0 } else { card_rect.top() - 1.0 };
                        ui.painter().line_segment(
                            [
                                egui::pos2(card_rect.left(), line_y),
                                egui::pos2(card_rect.right(), line_y),
                            ],
                            egui::Stroke::new(2.5, accent),
                        );
                        if any_released {
                            let target = if after { idx + 1 } else { idx };
                            pending_reorder = Some((drag_from, target));
                        }
                    }
                }

                let inner_rect = card_rect.shrink(6.0);
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                if let Some(tex) = state.thumb_textures.get(&thumb_key) {
                    let sz = tex.resolution_vec2();
                    let scale = (96.0 / sz.y.max(1.0)).min(76.0 / sz.x.max(1.0));
                    child.image((tex.id(), sz * scale));
                } else {
                    child.allocate_space(egui::vec2(68.0, 92.0));
                }
                child.add_space(6.0);
                child.vertical(|ui| {
                    ui.add_space(4.0);
                    let title = format!("Page {}", idx + 1);
                    if is_active {
                        ui.colored_label(accent, egui::RichText::new(title).strong());
                    } else {
                        ui.strong(title);
                    }
                    if let Some(s) = &summary {
                        let w = (s.media_box[2] - s.media_box[0]).abs().round();
                        let h = (s.media_box[3] - s.media_box[1]).abs().round();
                        let orient = if w > h { "Landscape" } else { "Portrait" };
                        ui.small(format!("{w}x{h}pt | {}°", s.rotation));
                        ui.small(orient);
                    }
                });

                // Comprehensive right-click menu for 1 or selected pages
                let sel_count = state.selected_pages.len().max(1);
                card_resp.context_menu(|ui| {
                    ui.small(if sel_count > 1 {
                        format!("{sel_count} Selected Pages")
                    } else {
                        format!("Page {} of {total}", idx + 1)
                    });
                    ui.separator();
                    if idx > 0 && ui.button("Move Up").clicked() {
                        ctx_action = Some(PageCtxAction::Move(idx, idx - 1));
                        ui.close();
                    }
                    if idx + 1 < total && ui.button("Move Down").clicked() {
                        ctx_action = Some(PageCtxAction::Move(idx, idx + 1));
                        ui.close();
                    }
                    if idx > 0 && ui.button("Move to Beginning").clicked() {
                        ctx_action = Some(PageCtxAction::Move(idx, 0));
                        ui.close();
                    }
                    if idx + 1 < total && ui.button("Move to End").clicked() {
                        ctx_action = Some(PageCtxAction::Move(idx, total));
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button("Rotate & Orientation...", |ui| {
                        if ui.button("Rotate +90° CW").clicked() {
                            ctx_action = Some(PageCtxAction::Rotate(90));
                            ui.close();
                        }
                        if ui.button("Rotate -90° CCW").clicked() {
                            ctx_action = Some(PageCtxAction::Rotate(-90));
                            ui.close();
                        }
                        if ui.button("Rotate 180°").clicked() {
                            ctx_action = Some(PageCtxAction::Rotate(180));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Set Portrait").clicked() {
                            ctx_action = Some(PageCtxAction::Orient(Orientation::Portrait));
                            ui.close();
                        }
                        if ui.button("Set Landscape").clicked() {
                            ctx_action = Some(PageCtxAction::Orient(Orientation::Landscape));
                            ui.close();
                        }
                    });
                    ui.menu_button("Resize Paper Size...", |ui| {
                        for (nm, sz) in [
                            ("A4", PaperSize::A4),
                            ("Letter", PaperSize::Letter),
                            ("Legal", PaperSize::Legal),
                            ("A3", PaperSize::A3),
                            ("A5", PaperSize::A5),
                        ] {
                            if ui.button(nm).clicked() {
                                ctx_action = Some(PageCtxAction::Resize(sz));
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Duplicate Selected Page(s)").clicked() {
                        ctx_action = Some(PageCtxAction::Duplicate);
                        ui.close();
                    }
                    if ui.button("Insert Blank Page After").clicked() {
                        ctx_action = Some(PageCtxAction::InsertBlankAfter(idx));
                        ui.close();
                    }
                    if ui.button("Insert Image(s) as Pages After...").clicked() {
                        ctx_action = Some(PageCtxAction::InsertImagesAfter(idx + 1));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Extract Page(s) to PDF File...").clicked() {
                        ctx_action = Some(PageCtxAction::ExtractToFile);
                        ui.close();
                    }
                    ui.menu_button("Extract Page(s) as Image...", |ui| {
                        ui.horizontal(|ui| {
                            ui.small("DPI:");
                            for dpi in [150u32, 300, 600] {
                                ui.selectable_value(&mut state.page_export_dpi, dpi, format!("{dpi}"));
                            }
                        });
                        ui.separator();
                        for &fmt in PageImageFormat::all() {
                            if ui.button(fmt.label()).clicked() {
                                ctx_action = Some(PageCtxAction::ExportImage(Some(fmt)));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("Save As (Choose Extension)...").clicked() {
                            ctx_action = Some(PageCtxAction::ExportImage(None));
                            ui.close();
                        }
                    });
                    if ui.button("OCR Scan Selected Page(s)").clicked() {
                        ctx_action = Some(PageCtxAction::OcrPages);
                        ui.close();
                    }
                    if ui.button("Open Page(s) in New Tab").clicked() {
                        ctx_action = Some(PageCtxAction::OpenInNewTab);
                        ui.close();
                    }
                    if ui.button("Send to Combine Queue").clicked() {
                        ctx_action = Some(PageCtxAction::SendToCombine);
                        ui.close();
                    }
                    if total > 1 && sel_count < total {
                        ui.separator();
                        if ui.button("Delete Selected Page(s)").clicked() {
                            ctx_action = Some(PageCtxAction::Delete);
                            ui.close();
                        }
                    }
                });

                ui.add_space(4.0);
            }
            if let Some(np) = next_page {
                state.set_active_page(np);
            }
        });

    if let Some((from, to)) = pending_reorder {
        state.dragging_page_idx = None;
        move_single_page_insert(state, from, to);
    }
    if let Some(act) = ctx_action {
        execute_page_ctx_action(state, act);
    }

    // Immediate drop feedback overlay when OS files are dragged over Pages panel
    let hovered_os = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    if hovered_os && pointer_pos.is_some_and(|p| panel_rect.contains(p)) {
        draw_drop_overlay(
            ui,
            panel_rect.shrink(4.0),
            accent,
            "Drop Images / PDF Here",
            "Images insert as PDF pages; PDFs open in new tab",
        );
    }
}

enum PageCtxAction {
    Move(usize, usize),
    Rotate(i32),
    Orient(Orientation),
    Resize(PaperSize),
    Duplicate,
    InsertBlankAfter(usize),
    InsertImagesAfter(usize),
    ExtractToFile,
    ExportImage(Option<PageImageFormat>),
    OcrPages,
    OpenInNewTab,
    SendToCombine,
    Delete,
}

fn execute_page_ctx_action(state: &mut AppState, act: PageCtxAction) {
    match act {
        PageCtxAction::Move(from, to) => move_single_page_insert(state, from, to),
        PageCtxAction::Rotate(deg) => {
            let pages = selected_or_active(state);
            let before = state.snapshot_before_mutation();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if rotate_pages(doc, &pages, deg).is_ok() {
                    state.commit_mutation(format!("Rotated {} page(s) {deg}°", pages.len()), before);
                }
            }
        }
        PageCtxAction::Orient(ori) => {
            let pages = selected_or_active(state);
            let before = state.snapshot_before_mutation();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if set_orientation(doc, &pages, ori).is_ok() {
                    state.commit_mutation(format!("Set orientation {:?}", ori), before);
                }
            }
        }
        PageCtxAction::Resize(sz) => {
            let pages = selected_or_active(state);
            let before = state.snapshot_before_mutation();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if resize_pages(doc, &pages, sz, ResizeMode::Fit).is_ok() {
                    state.commit_mutation("Resized selected page(s)", before);
                }
            }
        }
        PageCtxAction::Duplicate => duplicate_selected_pages(state),
        PageCtxAction::InsertBlankAfter(idx) => {
            let total = state.page_count();
            let before = state.snapshot_before_mutation();
            let paper = state.target_paper;
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                let mut blank = lopdf::Dictionary::new();
                let (w, h) = paper.dimensions_pt();
                let pages_id = doc
                    .catalog()
                    .ok()
                    .and_then(|c| c.get(b"Pages").ok())
                    .and_then(|o| o.as_reference().ok());
                if let Some(pages_root) = pages_id {
                    blank.set("Type", lopdf::Object::Name(b"Page".to_vec()));
                    blank.set("Parent", lopdf::Object::Reference(pages_root));
                    blank.set(
                        "MediaBox",
                        lopdf::Object::Array(vec![
                            lopdf::Object::Integer(0),
                            lopdf::Object::Integer(0),
                            lopdf::Object::Real(w),
                            lopdf::Object::Real(h),
                        ]),
                    );
                    let new_pid = doc.add_object(lopdf::Object::Dictionary(blank));
                    if let Ok(pages_dict) = doc.get_dictionary_mut(pages_root) {
                        if let Ok(lopdf::Object::Array(kids)) = pages_dict.get_mut(b"Kids") {
                            let pos = (idx + 1).min(kids.len());
                            kids.insert(pos, lopdf::Object::Reference(new_pid));
                        }
                        pages_dict.set("Count", lopdf::Object::Integer((total + 1) as i64));
                    }
                    state.commit_mutation(format!("Inserted blank page after {}", idx + 1), before);
                }
            }
        }
        PageCtxAction::InsertImagesAfter(insert_at) => insert_image_pages_dialog(state, insert_at),
        PageCtxAction::ExtractToFile => {
            state.ensure_core_synced();
            let pages = selected_or_active(state);
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_file_name("extracted.pdf")
                .save_file()
            {
                if let Some(doc) = state.handle.as_ref().and_then(|h| h.doc()) {
                    if let Ok(mut sub) = extract_pages(doc, &pages) {
                        if let Ok(bytes) = save_document_to_bytes(&mut sub) {
                            let _ = pede_ef_core::atomic_write(&path, &bytes);
                            state.log(format!("Extracted {} page(s) to {}", pages.len(), path.display()));
                        }
                    }
                }
            }
        }
        PageCtxAction::ExportImage(opt_fmt) => {
            let Some(pdf_bytes) = state.latest_pdf_bytes() else {
                return;
            };
            let pages = selected_or_active(state);
            let dpi = state.page_export_dpi;
            if pages.len() == 1 {
                let p = pages[0];
                let default_ext = opt_fmt.unwrap_or(PageImageFormat::Png).extension();
                if let Some(dest) = rfd::FileDialog::new()
                    .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "tiff", "ico", "tga"])
                    .set_file_name(&format!("page_{}.{}", p + 1, default_ext))
                    .save_file()
                {
                    let fmt = opt_fmt.unwrap_or_else(|| {
                        dest.extension()
                            .and_then(|e| e.to_str())
                            .and_then(PageImageFormat::from_extension)
                            .unwrap_or(PageImageFormat::Png)
                    });
                    match state.renderer.export_page_as_image_file(&pdf_bytes, p, dpi, fmt, &dest) {
                        Ok(written) => state.log(format!(
                            "Exported Page {} as {} ({written} bytes) to {}",
                            p + 1,
                            fmt.extension().to_ascii_uppercase(),
                            dest.display()
                        )),
                        Err(e) => state.log(format!("Page image export failed: {e}")),
                    }
                }
            } else {
                let fmt = opt_fmt.unwrap_or(PageImageFormat::Png);
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let mut ok_count = 0usize;
                    for &p in &pages {
                        let out = dir.join(format!("page_{:04}.{}", p + 1, fmt.extension()));
                        if state
                            .renderer
                            .export_page_as_image_file(&pdf_bytes, p, dpi, fmt, &out)
                            .is_ok()
                        {
                            ok_count += 1;
                        }
                    }
                    state.log(format!(
                        "Exported {ok_count}/{} page(s) as {} ({dpi} DPI) to {}",
                        pages.len(),
                        fmt.extension().to_ascii_uppercase(),
                        dir.display()
                    ));
                }
            }
        }
        PageCtxAction::OcrPages => {
            let pages = selected_or_active(state);
            state.start_ocr_scan(pages, None);
        }
        PageCtxAction::OpenInNewTab => {
            state.ensure_core_synced();
            let pages = selected_or_active(state);
            let extracted = state
                .handle
                .as_ref()
                .and_then(|h| h.doc())
                .and_then(|doc| extract_pages(doc, &pages).ok())
                .and_then(|mut sub| save_document_to_bytes(&mut sub).ok());
            if let Some(bytes) = extracted {
                if let Ok(h) = PdfDocumentHandle::from_bytes(bytes, None) {
                    state.new_empty_tab();
                    state.install_handle(h, format!("Opened {} extracted page(s) in new tab", pages.len()));
                    let tid = state.tabs[state.active_tab_idx].id;
                    state.tabs[state.active_tab_idx].title = format!("Pages-{tid}.pdf");
                }
            }
        }
        PageCtxAction::SendToCombine => {
            let pages = selected_or_active(state);
            let spec = pages
                .iter()
                .map(|p| (p + 1).to_string())
                .collect::<Vec<_>>()
                .join(",");
            if let Some(slot) = state.tabs.get(state.active_tab_idx) {
                state.merge_entries.push(MergeEntry {
                    source: MergeEntrySource::OpenTab(slot.id),
                    display_name: slot.title.clone(),
                    pages_spec: spec,
                });
            }
            state.show_merge_modal = true;
        }
        PageCtxAction::Delete => delete_selected_pages(state),
    }
}

fn move_single_page(state: &mut AppState, from: usize, to_idx: usize) {
    let total = state.page_count();
    if from >= total || to_idx >= total || from == to_idx {
        return;
    }
    let mut order: Vec<usize> = (0..total).collect();
    order.swap(from, to_idx);
    let before = state.snapshot_before_mutation();
    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
        if reorder_pages(doc, &order).is_ok() {
            state.active_page = to_idx;
            state.selected_pages.clear();
            state.selected_pages.insert(to_idx);
            state.commit_mutation(format!("Moved page {} -> {}", from + 1, to_idx + 1), before);
        }
    }
}

fn move_single_page_insert(state: &mut AppState, from: usize, insert_slot: usize) {
    let total = state.page_count();
    if from >= total {
        return;
    }
    let mut order: Vec<usize> = (0..total).collect();
    let item = order.remove(from);
    let mut target = insert_slot.min(order.len());
    if insert_slot > from && target > 0 {
        target = (insert_slot - 1).min(order.len());
    }
    order.insert(target, item);
    let before = state.snapshot_before_mutation();
    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
        if reorder_pages(doc, &order).is_ok() {
            state.active_page = target;
            state.selected_pages.clear();
            state.selected_pages.insert(target);
            state.commit_mutation(format!("Moved page {} -> position {}", from + 1, target + 1), before);
        }
    }
}

fn duplicate_selected_pages(state: &mut AppState) {
    let total = state.page_count();
    let sel = selected_or_active(state);
    let Some(last) = sel.last().copied() else {
        return;
    };
    let mut order: Vec<usize> = (0..total).collect();
    for (offset, &p) in sel.iter().enumerate() {
        order.insert((last + 1 + offset).min(order.len()), p);
    }
    let before = state.snapshot_before_mutation();
    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
        if reorder_pages(doc, &order).is_ok() {
            state.commit_mutation(format!("Duplicated {} page(s)", sel.len()), before);
        }
    }
}

fn delete_selected_pages(state: &mut AppState) {
    let total = state.page_count();
    let pages = selected_or_active(state);
    if pages.len() < total {
        let before = state.snapshot_before_mutation();
        if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
            if delete_pages(doc, &pages).is_ok() {
                state.selected_pages.clear();
                state.selected_pages.insert(0);
                state.commit_mutation(format!("Deleted {} page(s)", pages.len()), before);
            }
        }
    }
}

fn insert_image_pages_dialog(state: &mut AppState, insert_at: usize) {
    if let Some(files) = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "bmp", "webp"])
        .pick_files()
    {
        let blobs: Vec<Vec<u8>> = files.iter().filter_map(|p| std::fs::read(p).ok()).collect();
        if !blobs.is_empty() {
            let before = state.snapshot_before_mutation();
            let paper = state.target_paper;
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if insert_images_as_pages(doc, &blobs, insert_at, Some(paper)).is_ok() {
                    state.commit_mutation(format!("Inserted {} image page(s)", blobs.len()), before);
                }
            }
        }
    }
}

pub fn show_merge_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_merge_modal {
        return;
    }
    let mut open = state.show_merge_modal;
    let accent = to_color32(&state.theme.active.colors.accent);
    let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
    let any_released = ctx.input(|i| i.pointer.any_released());
    let has_os_hover = ctx.input(|i| !i.raw.hovered_files.is_empty());

    egui::Window::new("Combine / Merge PDFs, Open Tabs & Images")
        .open(&mut open)
        .default_width(980.0)
        .min_width(680.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label("Combine live open tabs, PDF files, or image files in any order. Double-click or drag tabs here to include live edits.");
            ui.horizontal_wrapped(|ui| {
                if ui.button("+ Add PDF(s)...").clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() {
                        for f in files {
                            let s = f.to_string_lossy().into_owned();
                            let name = f
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| s.clone());
                            state.merge_entries.push(MergeEntry {
                                source: MergeEntrySource::PdfFile(s),
                                display_name: name,
                                pages_spec: String::new(),
                            });
                        }
                    }
                }
                if ui.button("+ Add Image(s)...").clicked() {
                    if let Some(files) = rfd::FileDialog::new()
                        .add_filter("Images", &["png", "jpg", "jpeg", "bmp", "webp"])
                        .pick_files()
                    {
                        for f in files {
                            let s = f.to_string_lossy().into_owned();
                            let name = f
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| s.clone());
                            state.merge_entries.push(MergeEntry {
                                source: MergeEntrySource::ImageFile(s),
                                display_name: name,
                                pages_spec: "1".into(),
                            });
                        }
                    }
                }
                ui.menu_button("+ Add Open Tab", |ui| {
                    for slot in &state.tabs {
                        let has_doc = state.live_tab_bytes(slot.id).is_some();
                        if has_doc && ui.button(&slot.title).clicked() {
                            state.merge_entries.push(MergeEntry {
                                source: MergeEntrySource::OpenTab(slot.id),
                                display_name: slot.title.clone(),
                                pages_spec: String::new(),
                            });
                            ui.close();
                        }
                    }
                });
                if !state.merge_entries.is_empty() && ui.button("Clear").clicked() {
                    state.merge_entries.clear();
                    state.merge_preview_textures.clear();
                }
            });
            ui.separator();

            let mut swap_action: Option<(usize, isize)> = None;
            let mut remove_idx: Option<usize> = None;
            let len = state.merge_entries.len();
            let tab_titles: std::collections::HashMap<u64, String> =
                state.tabs.iter().map(|t| (t.id, t.title.clone())).collect();

            ui.columns(2, |cols| {
                cols[0].strong("Source Order & Page Selection");
                egui::ScrollArea::vertical()
                    .id_salt("merge_queue_scroll")
                    .max_height(340.0)
                    .show(&mut cols[0], |ui| {
                        if state.merge_entries.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.label("Drop PDFs, images, or drag an Open Document Tab here.");
                            });
                        }
                        for (i, entry) in state.merge_entries.iter_mut().enumerate() {
                            if let MergeEntrySource::OpenTab(tid) = entry.source {
                                if let Some(cur_title) = tab_titles.get(&tid) {
                                    entry.display_name = cur_title.clone();
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.monospace(format!("{}.", i + 1));
                                let tag = match &entry.source {
                                    MergeEntrySource::OpenTab(_) => "[Live Tab]",
                                    MergeEntrySource::PdfFile(_) => "[PDF]",
                                    MergeEntrySource::ImageFile(_) => "[Image]",
                                };
                                ui.colored_label(accent, tag);
                                let path_w = (ui.available_width() - 210.0).max(110.0);
                                match &mut entry.source {
                                    MergeEntrySource::OpenTab(_) => {
                                        ui.add_sized([path_w, 22.0], egui::Label::new(&entry.display_name).truncate());
                                    }
                                    MergeEntrySource::PdfFile(p) | MergeEntrySource::ImageFile(p) => {
                                        ui.add(egui::TextEdit::singleline(p).desired_width(path_w))
                                            .on_hover_text(p.as_str());
                                    }
                                }
                                if matches!(entry.source, MergeEntrySource::ImageFile(_)) {
                                    ui.add_sized([68.0, 22.0], egui::Label::new("Image"));
                                } else {
                                    ui.label("Pages:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut entry.pages_spec)
                                            .desired_width(58.0)
                                            .hint_text("all"),
                                    );
                                }
                                if small_icon_button(ui, IconKind::ArrowUp, "", false, accent, "Move up").clicked() && i > 0 {
                                    swap_action = Some((i, -1));
                                }
                                if small_icon_button(ui, IconKind::ArrowDown, "", false, accent, "Move down").clicked() && i + 1 < len {
                                    swap_action = Some((i, 1));
                                }
                                if small_icon_button(ui, IconKind::Trash, "", false, accent, "Remove").clicked() {
                                    remove_idx = Some(i);
                                }
                            });
                        }
                    });

                cols[1].strong("Live Scrollable Final Result Preview");
                render_merge_result_preview(ctx, &mut cols[1], state, accent);
            });

            if let Some((i, dir)) = swap_action {
                let target = (i as isize + dir) as usize;
                state.merge_entries.swap(i, target);
            }
            if let Some(r) = remove_idx {
                state.merge_entries.remove(r);
            }

            ui.separator();
            ui.horizontal(|ui| {
                let merge_btn = ui.add_enabled(
                    !state.merge_entries.is_empty(),
                    egui::Button::new("Merge & Open in New Tab"),
                );
                if merge_btn.clicked() {
                    perform_merge(state, true);
                }
                let replace_btn = ui.add_enabled(
                    !state.merge_entries.is_empty(),
                    egui::Button::new("Merge into Current Tab"),
                );
                if replace_btn.clicked() {
                    perform_merge(state, false);
                }
                if ui.button("Close").clicked() {
                    state.show_merge_modal = false;
                }
            });

            // Drop overlay & tab drop handling right inside Combine modal
            let modal_rect = ui.max_rect();
            if pointer_pos.is_some_and(|p| modal_rect.contains(p)) {
                if let Some(drag_tid) = state.dragging_tab_id {
                    draw_drop_overlay(
                        ui,
                        modal_rect,
                        accent,
                        "Drop Tab into Combine Queue",
                        "Live edits in this tab stay synced automatically",
                    );
                    if any_released {
                        if let Some(title) = state.tab_title_by_id(drag_tid).map(str::to_owned) {
                            state.merge_entries.push(MergeEntry {
                                source: MergeEntrySource::OpenTab(drag_tid),
                                display_name: title.clone(),
                                pages_spec: String::new(),
                            });
                            state.log(format!("Added live tab '{title}' to Combine"));
                        }
                        state.dragging_tab_id = None;
                    }
                } else if has_os_hover {
                    draw_drop_overlay(
                        ui,
                        modal_rect,
                        accent,
                        "Drop PDFs or Images Here",
                        "Files append to the combine order below",
                    );
                }
            }
        });

    if !open {
        state.show_merge_modal = false;
    }
}

fn render_merge_result_preview(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    state: &mut AppState,
    accent: egui::Color32,
) {
    let entries = state.merge_entries.clone();
    if entries.is_empty() {
        ui.label("Final merged page sequence will preview here.");
        return;
    }

    let mut preview_slots: Vec<(String, String, Option<Vec<u8>>, usize, bool)> = Vec::new();
    for entry in &entries {
        match &entry.source {
            MergeEntrySource::OpenTab(tid) => {
                if let Some(bytes) = state.live_tab_bytes(*tid) {
                    let count = lopdf::Document::load_mem(&bytes)
                        .map(|d| d.get_pages().len())
                        .unwrap_or(1)
                        .max(1);
                    let pages: Vec<usize> = parse_page_list(&entry.pages_spec)
                        .unwrap_or_else(|| (0..count).collect())
                        .into_iter()
                        .filter(|&p| p < count)
                        .collect();
                    let key_base = format!("tab:{tid}:{}", bytes.len());
                    for (idx, p) in pages.into_iter().enumerate() {
                        preview_slots.push((
                            key_base.clone(),
                            format!("{} · p.{}", entry.display_name, p + 1),
                            if idx == 0 { Some(bytes.to_vec()) } else { None },
                            p,
                            false,
                        ));
                    }
                }
            }
            MergeEntrySource::PdfFile(path) => {
                if let Ok(bytes) = std::fs::read(path) {
                    let count = lopdf::Document::load_mem(&bytes)
                        .map(|d| d.get_pages().len())
                        .unwrap_or(1)
                        .max(1);
                    let pages: Vec<usize> = parse_page_list(&entry.pages_spec)
                        .unwrap_or_else(|| (0..count).collect())
                        .into_iter()
                        .filter(|&p| p < count)
                        .collect();
                    let key_base = format!("pdf:{path}");
                    for p in pages {
                        preview_slots.push((
                            key_base.clone(),
                            format!("{} · p.{}", entry.display_name, p + 1),
                            None,
                            p,
                            false,
                        ));
                    }
                }
            }
            MergeEntrySource::ImageFile(path) => {
                preview_slots.push((
                    format!("img:{path}"),
                    format!("{} · Image", entry.display_name),
                    None,
                    0,
                    true,
                ));
            }
        }
    }

    ui.small(format!("Output pages: {}", preview_slots.len()));
    let mut rendered_this_frame = 0usize;
    let mut need_more = false;
    let mut loaded_pdfs: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();

    egui::ScrollArea::vertical()
        .id_salt("merge_preview_scroll")
        .max_height(330.0)
        .show(ui, |ui| {
            for (out_idx, (key_base, label, inline_bytes, src_pg, is_img)) in
                preview_slots.iter().enumerate()
            {
                let cache_key = (key_base.clone(), *src_pg);
                if !state.merge_preview_textures.contains_key(&cache_key) && rendered_this_frame < 3 {
                    let rgba_opt = if *is_img {
                        let path = key_base.strip_prefix("img:").unwrap_or("");
                        std::fs::read(path).ok().and_then(|b| {
                            image::load_from_memory(&b).ok().map(|im| {
                                let th = im.thumbnail(140, 180).to_rgba8();
                                (th.width(), th.height(), th.into_raw())
                            })
                        })
                    } else {
                        let pdf_bytes_opt = if let Some(b) = inline_bytes {
                            Some(b.clone())
                        } else if let Some(cached) = loaded_pdfs.get(key_base) {
                            Some(cached.clone())
                        } else if let Some(path) = key_base.strip_prefix("pdf:") {
                            if let Ok(b) = std::fs::read(path) {
                                loaded_pdfs.insert(key_base.clone(), b.clone());
                                Some(b)
                            } else {
                                None
                            }
                        } else if let Some(tid_str) = key_base
                            .strip_prefix("tab:")
                            .and_then(|s| s.split(':').next())
                            .and_then(|n| n.parse::<u64>().ok())
                        {
                            state.live_tab_bytes(tid_str).map(|a| a.to_vec())
                        } else {
                            None
                        };
                        pdf_bytes_opt.and_then(|b| {
                            state
                                .renderer
                                .render_thumbnail_bytes(&b, *src_pg, 140)
                                .ok()
                                .map(|f| (f.width, f.height, f.rgba))
                        })
                    };
                    if let Some((w, h, rgba)) = rgba_opt {
                        let color_img = egui::ColorImage::from_rgba_unmultiplied(
                            [w as usize, h as usize],
                            &rgba,
                        );
                        let tex = ctx.load_texture(
                            format!("merge_prev_{}_{}", key_base, src_pg),
                            color_img,
                            egui::TextureOptions::LINEAR,
                        );
                        state.merge_preview_textures.insert(cache_key.clone(), tex);
                        rendered_this_frame += 1;
                    }
                } else if !state.merge_preview_textures.contains_key(&cache_key) {
                    need_more = true;
                }

                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("#{}", out_idx + 1));
                        if let Some(tex) = state.merge_preview_textures.get(&cache_key) {
                            let sz = tex.resolution_vec2();
                            let scale = (96.0 / sz.y.max(1.0)).min(1.0);
                            ui.image(egui::load::SizedTexture::new(tex.id(), sz * scale));
                        } else {
                            ui.colored_label(accent, "[Loading thumbnail...]");
                        }
                        ui.vertical(|ui| {
                            ui.label(label);
                        });
                    });
                });
            }
        });

    if need_more {
        ctx.request_repaint_after(std::time::Duration::from_millis(20));
    }
}

fn perform_merge(state: &mut AppState, new_tab: bool) {
    enum LoadedSource {
        Doc(lopdf::Document, Option<Vec<usize>>),
        Img(Vec<u8>),
        Path(MergeSourceSpec),
    }

    let mut prepared = Vec::with_capacity(state.merge_entries.len());
    for entry in &state.merge_entries {
        let pages = parse_page_list(&entry.pages_spec);
        match &entry.source {
            MergeEntrySource::OpenTab(tid) => {
                if let Some(bytes) = state.live_tab_bytes(*tid) {
                    if let Ok(doc) = lopdf::Document::load_mem(&bytes) {
                        prepared.push(LoadedSource::Doc(doc, pages));
                    }
                }
            }
            MergeEntrySource::PdfFile(p) => {
                prepared.push(LoadedSource::Path(MergeSourceSpec {
                    path: PathBuf::from(p),
                    pages,
                }));
            }
            MergeEntrySource::ImageFile(p) => {
                if let Ok(bytes) = std::fs::read(p) {
                    prepared.push(LoadedSource::Img(bytes));
                }
            }
        }
    }

    if prepared.is_empty() {
        state.log("No valid sources available to combine.");
        return;
    }

    let paper = state.target_paper;
    let inputs: Vec<MergeInput<'_>> = prepared
        .iter()
        .map(|src| match src {
            LoadedSource::Doc(doc, pages) => MergeInput::Document {
                doc,
                pages: pages.clone(),
            },
            LoadedSource::Img(bytes) => MergeInput::ImageBytes {
                bytes: bytes.clone(),
                paper: Some(paper),
            },
            LoadedSource::Path(spec) => MergeInput::Path(spec.clone()),
        })
        .collect();

    match merge_pdfs(&inputs) {
        Ok(mut merged) => {
            if let Ok(bytes) = save_document_to_bytes(&mut merged) {
                if let Ok(h) = PdfDocumentHandle::from_bytes(bytes, None) {
                    if new_tab {
                        state.new_empty_tab();
                    }
                    state.project = None;
                    state.install_handle(h, format!("Merged {} item(s)", prepared.len()));
                    let tid = state.tabs[state.active_tab_idx].id;
                    state.tabs[state.active_tab_idx].title = format!("Combined-{tid}.pdf");
                    state.show_merge_modal = false;
                }
            }
        }
        Err(e) => state.log(format!("Merge failed: {e}")),
    }
}

fn selected_or_active(state: &AppState) -> Vec<usize> {
    if state.selected_pages.is_empty() {
        vec![state.active_page]
    } else {
        state.selected_pages.iter().copied().collect()
    }
}

fn parse_page_list(spec: &str) -> Option<Vec<usize>> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for part in trimmed.split(',') {
        let p = part.trim();
        if let Some((a, b)) = p.split_once('-') {
            if let (Ok(s), Ok(e)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                if s >= 1 && e >= s {
                    for v in s..=e {
                        out.push(v - 1);
                    }
                } else if s >= 1 && s > e && e >= 1 {
                    for v in (e..=s).rev() {
                        out.push(v - 1);
                    }
                }
            }
        } else if let Ok(v) = p.parse::<usize>() {
            if v >= 1 {
                out.push(v - 1);
            }
        }
    }
    if out.is_empty() { None } else { Some(out) }
}
