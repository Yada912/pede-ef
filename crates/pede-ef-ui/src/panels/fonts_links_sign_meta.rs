use crate::state::{ActiveTool, AppState};
use eframe::egui;
use pede_ef_core::atomic_write;
use pede_ef_core::ops::fonts::{extract_font_binary, generate_font_set_package};
use pede_ef_core::ops::links::{add_link, remove_link, update_link, LinkTarget};
use pede_ef_core::ops::metadata::write_metadata;
use pede_ef_core::ops::sign::{add_signature, SignatureAppearance, SignatureOptions};

pub fn show_fonts_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("Open a PDF to inspect fonts.");
        return;
    }
    state.ensure_panel_inspection_synced(true);

    ui.horizontal_wrapped(|ui| {
        if ui.button("Generate Font Set & Searcher Handoff...").clicked() {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                if let Some(doc) = state.handle.as_ref().and_then(|h| h.doc()) {
                    match generate_font_set_package(doc, &dir, None) {
                        Ok(rep) => {
                            state.log(format!(
                                "Generated font searcher handoff ({} fonts) at {}",
                                rep.artifacts.len(),
                                rep.handoff_html
                            ));
                        }
                        Err(e) => state.log(format!("Font export failed: {e}")),
                    }
                }
            }
        }
    });
    ui.separator();

    let fonts = state.doc_fonts.clone();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for f in &fonts {
            egui::Frame::NONE
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(&f.clean_name);
                        if !f.complete_languages.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(16, 185, 129),
                                format!("Full: {}", f.complete_languages.join(", ")),
                            );
                        }
                    });
                    ui.small(format!(
                        "{} | {} | {} | {} glyphs ({:.0}% Latin) | Embedded: {}",
                        f.base_font,
                        f.subtype,
                        if f.is_subset { "Subset" } else { "Full" },
                        f.glyph_count,
                        f.latin_coverage_pct,
                        f.extractable_format
                            .as_deref()
                            .or(f.embedded_extension.as_deref())
                            .unwrap_or("No")
                    ));
                    if let Some(ext) = f.extractable_format.as_deref() {
                        let btn_label = if !f.complete_languages.is_empty() {
                            format!("Extract Full Font (.{})...", ext.to_ascii_uppercase())
                        } else {
                            format!("Extract Embedded Font (.{})...", ext)
                        };
                        if ui.small_button(btn_label).clicked() {
                            if let Some(doc) = state.handle.as_ref().and_then(|h| h.doc()) {
                                match extract_font_binary(doc, f) {
                                    Ok((bytes, out_ext)) => {
                                        let default_name = format!(
                                            "{}.{}",
                                            f.clean_name
                                                .chars()
                                                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                                                .collect::<String>(),
                                            out_ext
                                        );
                                        if let Some(path) = rfd::FileDialog::new()
                                            .add_filter("Font", &[out_ext, "ttf", "otf"])
                                            .set_file_name(&default_name)
                                            .save_file()
                                        {
                                            match atomic_write(&path, &bytes) {
                                                Ok(()) => state.log(format!(
                                                    "Extracted font '{}' ({} bytes) to {}",
                                                    f.clean_name,
                                                    bytes.len(),
                                                    path.display()
                                                )),
                                                Err(e) => state.log(format!("Save font failed: {e}")),
                                            }
                                        }
                                    }
                                    Err(e) => state.log(format!("Extract font failed: {e}")),
                                }
                            }
                        }
                    }
                    if !f.sample_text.is_empty() {
                        ui.monospace(&f.sample_text);
                    }
                });
            ui.add_space(4.0);
        }
    });
}

pub fn show_links_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("Open a PDF to inspect hyperlinks.");
        return;
    }
    state.ensure_panel_inspection_synced(false);

    ui.strong("Add / Click-Place Link");
    ui.horizontal(|ui| {
        ui.label("URI:");
        ui.text_edit_singleline(&mut state.link_uri_draft);
        if ui.button("Add @ Top").clicked() {
            let before = state.snapshot_before_mutation();
            let page = state.active_page;
            let uri = state.link_uri_draft.clone();
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if add_link(doc, page, [72.0, 700.0, 260.0, 720.0], LinkTarget::Uri(uri.clone())).is_ok() {
                    state.commit_mutation(format!("Added link {uri}"), before);
                }
            }
        }
    });
    ui.separator();

    let links = state.page_links.clone();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, lk) in links.iter().enumerate() {
            ui.horizontal(|ui| {
                let desc = match &lk.target {
                    LinkTarget::Uri(u) => format!("[{i}] URI: {u}"),
                    LinkTarget::GoToPage(p) => format!("[{i}] Page {}", p + 1),
                    LinkTarget::Other(s) => format!("[{i}] {s}"),
                };
                if ui
                    .selectable_label(state.selected_link_idx == Some(i), desc)
                    .clicked()
                {
                    state.selected_link_idx = Some(i);
                    if let LinkTarget::Uri(u) = &lk.target {
                        state.link_uri_draft = u.clone();
                    }
                }
                if ui.small_button("Update URI").clicked() {
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    let uri = state.link_uri_draft.clone();
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        if update_link(doc, page, lk.object_id, None, Some(LinkTarget::Uri(uri.clone()))).is_ok() {
                            state.commit_mutation(format!("Updated link to {uri}"), before);
                        }
                    }
                }
                if ui.small_button("Delete").clicked() {
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        if remove_link(doc, page, lk.object_id).unwrap_or(false) {
                            state.commit_mutation("Removed link", before);
                        }
                    }
                }
            });
        }
    });
}

pub fn show_sign_panel(ui: &mut egui::Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        ui.label("Signer Name:");
        ui.text_edit_singleline(&mut state.signer_name);
    });
    ui.horizontal(|ui| {
        ui.label("Typed Sig:");
        ui.text_edit_singleline(&mut state.typed_signature);
    });

    ui.label("Draw Freehand Signature:");
    let (pad_rect, pad_resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width().max(220.0), 110.0), egui::Sense::drag());
    let painter = ui.painter_at(pad_rect);
    painter.rect_filled(pad_rect, 2.0, egui::Color32::WHITE);
    painter.rect_stroke(
        pad_rect,
        2.0,
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );

    if pad_resp.dragged() {
        if let Some(pos) = pad_resp.interact_pointer_pos() {
            let nx = ((pos.x - pad_rect.min.x) / pad_rect.width()).clamp(0.0, 1.0);
            let ny = (1.0 - (pos.y - pad_rect.min.y) / pad_rect.height()).clamp(0.0, 1.0);
            state.cur_sig_stroke.push((nx, ny));
        }
    } else if !state.cur_sig_stroke.is_empty() {
        let finished = std::mem::take(&mut state.cur_sig_stroke);
        state.sig_strokes.push(finished);
    }

    let draw_stroke = |pts: &[(f32, f32)]| {
        if pts.len() < 2 {
            return;
        }
        let screen_pts: Vec<egui::Pos2> = pts
            .iter()
            .map(|&(nx, ny)| {
                egui::pos2(
                    pad_rect.min.x + nx * pad_rect.width(),
                    pad_rect.min.y + (1.0 - ny) * pad_rect.height(),
                )
            })
            .collect();
        painter.add(egui::Shape::line(
            screen_pts,
            egui::Stroke::new(2.0, egui::Color32::from_rgb(15, 40, 130)),
        ));
    };
    for s in &state.sig_strokes {
        draw_stroke(s);
    }
    draw_stroke(&state.cur_sig_stroke);

    ui.horizontal_wrapped(|ui| {
        if ui.button("Clear Pad").clicked() {
            state.sig_strokes.clear();
            state.cur_sig_stroke.clear();
        }
        if ui.button("Arm Click-to-Place Sign Tool").clicked() {
            state.active_tool = ActiveTool::Sign;
        }
        if ui.button("Place Stamp Now").clicked() && state.handle.is_some() {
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
                if add_signature(doc, page, [72.0, 72.0, 180.0, 48.0], &appearance, &opts).is_ok() {
                    state.commit_mutation("Placed signature", before);
                }
            }
        }
    });
}

pub fn show_metadata_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("Open a PDF to edit metadata.");
        return;
    }
    state.ensure_panel_inspection_synced(false);

    let mut title = state.metadata.title.clone().unwrap_or_default();
    let mut author = state.metadata.author.clone().unwrap_or_default();
    let mut subject = state.metadata.subject.clone().unwrap_or_default();
    let mut keywords = state.metadata.keywords.clone().unwrap_or_default();
    let mut creator = state.metadata.creator.clone().unwrap_or_default();
    let mut producer = state.metadata.producer.clone().unwrap_or_default();

    let mut changed = false;
    egui::Grid::new("meta_grid").num_columns(2).show(ui, |ui| {
        ui.label("Title:");
        changed |= ui.text_edit_singleline(&mut title).changed();
        ui.end_row();
        ui.label("Author:");
        changed |= ui.text_edit_singleline(&mut author).changed();
        ui.end_row();
        ui.label("Subject:");
        changed |= ui.text_edit_singleline(&mut subject).changed();
        ui.end_row();
        ui.label("Keywords:");
        changed |= ui.text_edit_singleline(&mut keywords).changed();
        ui.end_row();
        ui.label("Creator:");
        changed |= ui.text_edit_singleline(&mut creator).changed();
        ui.end_row();
        ui.label("Producer:");
        changed |= ui.text_edit_singleline(&mut producer).changed();
        ui.end_row();
    });

    if changed {
        state.metadata.title = (!title.is_empty()).then_some(title);
        state.metadata.author = (!author.is_empty()).then_some(author);
        state.metadata.subject = (!subject.is_empty()).then_some(subject);
        state.metadata.keywords = (!keywords.is_empty()).then_some(keywords);
        state.metadata.creator = (!creator.is_empty()).then_some(creator);
        state.metadata.producer = (!producer.is_empty()).then_some(producer);
    }

    if ui.button("Apply Metadata (Info + XMP)").clicked() {
        let before = state.snapshot_before_mutation();
        let meta = state.metadata.clone();
        if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
            if write_metadata(doc, &meta).is_ok() {
                state.commit_mutation("Updated PDF metadata", before);
            }
        }
    }
}
