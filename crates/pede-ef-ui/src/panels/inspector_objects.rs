use crate::app::{open_add_link_for_selection, trigger_qr_scan_selection};
use crate::canvas::{
    apply_object_transform, apply_style_to_selection, commit_inline_text_edit,
    copy_image_to_clipboard, copy_text_formatting, copy_text_to_clipboard,
    copy_visual_image_to_clipboard, extract_selected_visual_image_dialog, paste_text_formatting,
};
use crate::icons::{draw_icon, icon_button, IconKind};
use crate::state::{fit_image_placement, format_byte_size, ActiveTool, AppState, SelectSimilarMode};
use crate::theme::to_color32;
use crate::widgets::{figma_number_field, show_grouped_font_picker};
use eframe::egui;
use pede_ef_core::atomic_write;
use pede_ef_core::ops::images::{add_image_to_page, extract_image_original, remove_image_from_page, ImagePlacement};
use pede_ef_core::ops::text::edit_text_run;
use pede_ef_core::ops::vectors::export_vector_to_svg;
use pede_ef_render::{
    render_atlas_text_to_png, AlignEdge, ImageExtractMode, ObjectStyleUpdate, ObjectTransform,
    OcrMode, ShapeKind, VisualObjectKind,
};

pub fn show_inspector(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("Open a PDF to inspect elements.");
        return;
    }

    let accent = to_color32(&state.theme.active.colors.accent);
    let sel_count = state.selected_visual_objects.len();

    egui::ScrollArea::vertical().show(ui, |ui| {
        if state.selection_union_bounds_pt().is_none() {
            egui::Frame::NONE
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    let doc_name = state
                        .tabs
                        .get(state.active_tab_idx)
                        .map(|t| t.title.as_str())
                        .unwrap_or("Document");
                    ui.strong("Selected PDF & Page Properties");
                    ui.small(format!(
                        "{doc_name} · Page {} of {}",
                        state.active_page + 1,
                        state.page_count().max(1)
                    ));
                    if let Some((pw, ph)) = state.rendered_page_dimensions.get(&state.active_page).copied().or_else(|| {
                        state.handle.as_ref().and_then(|h| h.pages.get(state.active_page)).map(|p| {
                            ((p.media_box[2] - p.media_box[0]).abs(), (p.media_box[3] - p.media_box[1]).abs())
                        })
                    }) {
                        ui.small(format!(
                            "Dimensions: {:.1} × {:.1} pt ({:.1} × {:.1} mm)",
                            pw,
                            ph,
                            pw * 25.4 / 72.0,
                            ph * 25.4 / 72.0
                        ));
                    }
                    let disk_str = state
                        .disk_file_size_bytes
                        .map(format_byte_size)
                        .unwrap_or_else(|| "Unsaved".into());
                    let pot_str = state
                        .potential_file_size_bytes()
                        .map(format_byte_size)
                        .unwrap_or_else(|| "0 B".into());
                    ui.small(format!("Size: {disk_str} -> After edits: {pot_str}"));

                    ui.separator();
                    ui.strong("OCR Scan & Text Arrangement");
                    ui.small("Uses Windows OCR + column ordering & font matching to turn scanned text into editable blocks.");
                    ui.horizontal_wrapped(|ui| {
                        ui.small("Lang:");
                        egui::ComboBox::from_id_salt("ocr_lang_combo")
                            .selected_text(&state.ocr_selected_lang)
                            .width(86.0)
                            .show_ui(ui, |ui| {
                                for l in &state.ocr_languages {
                                    ui.selectable_value(&mut state.ocr_selected_lang, l.clone(), l);
                                }
                            });
                        if ui.small_button("Detect").on_hover_text("Detect installed OS OCR language packs").clicked() {
                            state.refresh_ocr_languages();
                        }
                        ui.small("DPI:");
                        egui::ComboBox::from_id_salt("ocr_dpi_combo")
                            .selected_text(format!("{}", state.ocr_dpi))
                            .width(62.0)
                            .show_ui(ui, |ui| {
                                for d in [150u32, 240, 300] {
                                    ui.selectable_value(&mut state.ocr_dpi, d, format!("{d}"));
                                }
                            });
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.small("Mode:");
                        ui.selectable_value(&mut state.ocr_mode, OcrMode::ApproximateFont, "Approx Font");
                        ui.selectable_value(&mut state.ocr_mode, OcrMode::GenerateVectorFont, "Vector .ttf");
                        ui.selectable_value(&mut state.ocr_mode, OcrMode::CroppedGlyphAtlas, "Crop Atlas");
                    });
                    ui.checkbox(
                        &mut state.ocr_replace_background,
                        "Cover scanned raster behind arranged text",
                    );
                    ui.checkbox(
                        &mut state.ocr_mimic_scan,
                        "Mimic scanned font size, width & scan ink appearance",
                    );
                    state.ocr_generate_font = state.ocr_mode == OcrMode::GenerateVectorFont;
                    ui.horizontal_wrapped(|ui| {
                        let can_scan = !state.ocr_in_progress && state.page_count() > 0;
                        if ui
                            .add_enabled(can_scan, egui::Button::new("OCR Scan Current Page"))
                            .clicked()
                        {
                            state.start_ocr_scan(vec![state.active_page], None);
                        }
                        if ui
                            .add_enabled(can_scan, egui::Button::new("OCR All Pages"))
                            .clicked()
                        {
                            let all: Vec<usize> = (0..state.page_count()).collect();
                            state.start_ocr_scan(all, None);
                        }
                    });
                    if state.ocr_in_progress {
                        ui.colored_label(accent, "Scanning page(s) with OCR model...");
                    } else if let Some(summary) = &state.ocr_last_summary {
                        ui.small(summary);
                    }
                    if !state.ocr_suggested_fonts.is_empty() {
                        ui.small("Nearest similar installed fonts:");
                        let suggestions = state.ocr_suggested_fonts.clone();
                        ui.horizontal_wrapped(|ui| {
                            for fam in suggestions {
                                if ui.small_button(&fam).clicked() {
                                    state.textbox_font = fam.clone();
                                    state.log(format!("Selected OCR-matched font '{fam}'"));
                                }
                            }
                        });
                    }
                    if let Some(ttf_bytes) = state.ocr_generated_ttf.clone() {
                        let glyph_cnt = state.ocr_generated_chars.len();
                        ui.horizontal_wrapped(|ui| {
                            ui.small(format!("Scan Vector Font ({glyph_cnt} glyphs):"));
                            if ui.small_button("Save .ttf...").clicked() {
                                if let Some(dest) = rfd::FileDialog::new()
                                    .set_file_name("scanned_font.ttf")
                                    .add_filter("TrueType Font", &["ttf"])
                                    .save_file()
                                {
                                    let _ = atomic_write(&dest, &ttf_bytes);
                                    state.log(format!("Saved scanned vector font to {}", dest.display()));
                                }
                            }
                        });
                    }

                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Add Watermark...").clicked() {
                            state.show_watermark_modal = true;
                        }
                        if ui.small_button("Metadata & Signatures...").clicked() {
                            state.focus_panel(pede_ef_plugin_api::PanelId::Metadata);
                        }
                    });
                });
            ui.separator();
        }
        if let Some([bx, by, bw, bh]) = state.selection_union_bounds_pt() {
            let primary = state.selected_visual_object().cloned();
            ui.horizontal(|ui| {
                let heading = if sel_count > 1 {
                    format!("{sel_count} Objects Selected")
                } else if let Some(vo) = &primary {
                    format!("{:?} #{}", vo.kind, vo.object_index)
                } else {
                    "Selection".into()
                };
                ui.strong(heading);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, IconKind::Duplicate, 22.0, false, accent, "Duplicate (Ctrl+D)").clicked() {
                        state.duplicate_selection();
                    }
                    if icon_button(ui, IconKind::Copy, 22.0, false, accent, "Copy to Clipboard Tab (Ctrl+C)").clicked() {
                        state.copy_selection_to_clipboard();
                    }
                });
            });

            // Figma Align & Transform strip
            ui.horizontal_wrapped(|ui| {
                if icon_button(ui, IconKind::AlignLeft, 22.0, false, accent, "Align Left (Alt+A)").clicked() {
                    apply_object_transform(state, ObjectTransform::Align(AlignEdge::Left), "Align Left");
                }
                if icon_button(ui, IconKind::AlignCenterH, 22.0, false, accent, "Align Center H (Alt+H)").clicked() {
                    apply_object_transform(state, ObjectTransform::Align(AlignEdge::CenterH), "Align Center H");
                }
                if icon_button(ui, IconKind::AlignRight, 22.0, false, accent, "Align Right (Alt+D)").clicked() {
                    apply_object_transform(state, ObjectTransform::Align(AlignEdge::Right), "Align Right");
                }
                if icon_button(ui, IconKind::AlignTop, 22.0, false, accent, "Align Top (Alt+W)").clicked() {
                    apply_object_transform(state, ObjectTransform::Align(AlignEdge::Top), "Align Top");
                }
                if icon_button(ui, IconKind::AlignCenterV, 22.0, false, accent, "Align Center V (Alt+V)").clicked() {
                    apply_object_transform(state, ObjectTransform::Align(AlignEdge::CenterV), "Align Center V");
                }
                if icon_button(ui, IconKind::AlignBottom, 22.0, false, accent, "Align Bottom (Alt+S)").clicked() {
                    apply_object_transform(state, ObjectTransform::Align(AlignEdge::Bottom), "Align Bottom");
                }
                ui.separator();
                if icon_button(ui, IconKind::FlipH, 22.0, false, accent, "Flip Horizontal (Shift+H)").clicked() {
                    apply_object_transform(state, ObjectTransform::FlipHorizontal, "Flip Horizontal");
                }
                if icon_button(ui, IconKind::FlipV, 22.0, false, accent, "Flip Vertical (Shift+V)").clicked() {
                    apply_object_transform(state, ObjectTransform::FlipVertical, "Flip Vertical");
                }
                if icon_button(ui, IconKind::RotateCCW, 22.0, false, accent, "Rotate -90°").clicked() {
                    apply_object_transform(state, ObjectTransform::RotateDeg(-90.0), "Rotate -90°");
                }
                if icon_button(ui, IconKind::RotateCW, 22.0, false, accent, "Rotate +90°").clicked() {
                    apply_object_transform(state, ObjectTransform::RotateDeg(90.0), "Rotate +90°");
                }
                if icon_button(ui, IconKind::Trash, 22.0, false, accent, "Delete selection (Del)").clicked() {
                    apply_object_transform(state, ObjectTransform::Delete, "Deleted selection");
                }
            });

            // Position & Dimensions (scrubbable icon OR math equations like 595/2)
            ui.add_space(4.0);
            ui.small("Layout (drag label or type math e.g. 595/2)");
            let mut next_x = bx;
            let mut next_y = by;
            let mut next_w = bw;
            let mut next_h = bh;
            let mut bounds_dirty = false;

            ui.columns(2, |cols| {
                let id_x = cols[0].scope_id().with("insp_x");
                if let Some(v) = figma_number_field(&mut cols[0], id_x, "X", bx, "", -5000.0, 10000.0, 1.0) {
                    next_x = v;
                    bounds_dirty = true;
                }
                let id_y = cols[1].scope_id().with("insp_y");
                if let Some(v) = figma_number_field(&mut cols[1], id_y, "Y", by, "", -5000.0, 10000.0, 1.0) {
                    next_y = v;
                    bounds_dirty = true;
                }
            });
            ui.horizontal(|ui| {
                let half_w = ((ui.available_width() - 32.0) * 0.5).max(80.0);
                ui.allocate_ui(egui::vec2(half_w, 24.0), |ui| {
                    let id_w = ui.scope_id().with("insp_w");
                    if let Some(v) = figma_number_field(ui, id_w, "W", bw, "", 2.0, 10000.0, 1.0) {
                        next_w = v;
                        if state.aspect_lock && bw > 0.1 {
                            next_h = (bh * (v / bw)).max(2.0);
                        }
                        bounds_dirty = true;
                    }
                });
                ui.allocate_ui(egui::vec2(half_w, 24.0), |ui| {
                    let id_h = ui.scope_id().with("insp_h");
                    if let Some(v) = figma_number_field(ui, id_h, "H", bh, "", 2.0, 10000.0, 1.0) {
                        next_h = v;
                        if state.aspect_lock && bh > 0.1 {
                            next_w = (bw * (v / bh)).max(2.0);
                        }
                        bounds_dirty = true;
                    }
                });
                let lock_ic = if state.aspect_lock { IconKind::Lock } else { IconKind::Unlock };
                if icon_button(ui, lock_ic, 22.0, state.aspect_lock, accent, "Lock aspect ratio").clicked() {
                    state.aspect_lock = !state.aspect_lock;
                }
            });
            if bounds_dirty {
                apply_object_transform(
                    state,
                    ObjectTransform::SetBounds {
                        x_pt: next_x,
                        y_pt: next_y,
                        width_pt: next_w,
                        height_pt: next_h,
                    },
                    "Edited layout bounds",
                );
            }

            let cur_rot = primary.as_ref().map(|o| o.rotation_deg as f64).unwrap_or(0.0);
            let id_rot = ui.scope_id().with("insp_rot");
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                draw_icon(ui.painter(), icon_rect, IconKind::Angle, accent);
                if let Some(target_rot) = figma_number_field(ui, id_rot, "Rot", cur_rot, "°", -360.0, 360.0, 1.0) {
                    let delta = (target_rot - cur_rot) as f32;
                    if delta.abs() > 0.05 {
                        apply_object_transform(state, ObjectTransform::RotateDeg(delta), &format!("Rotate {:.1}°", target_rot));
                    }
                }
            });

            // Fill & Stroke Styling (works on single OR multi-selected Path/Text groups!)
            let selected_has_path_or_text = state.visual_layout.objects.iter().any(|o| {
                state.selected_visual_objects.contains(&o.object_index)
                    && matches!(o.kind, VisualObjectKind::Path | VisualObjectKind::Text | VisualObjectKind::Form)
            });
            if selected_has_path_or_text {
                ui.separator();
                ui.strong("Fill & Stroke (Single / Group)");
                let def_fill = primary
                    .as_ref()
                    .and_then(|o| o.fill_rgba)
                    .unwrap_or([59, 130, 246, 255]);
                let mut fill_col = def_fill;
                let mut fill_on = primary.as_ref().is_some_and(|o| o.is_filled);
                let mut upd = ObjectStyleUpdate::default();
                let mut style_dirty = false;

                ui.horizontal(|ui| {
                    if ui.checkbox(&mut fill_on, "Fill").changed() {
                        upd.fill_enabled = Some(fill_on);
                        style_dirty = true;
                    }
                    if ui.color_edit_button_srgba_unmultiplied(&mut fill_col).changed() {
                        upd.fill_rgba = Some(fill_col);
                        upd.fill_enabled = Some(true);
                        style_dirty = true;
                    }
                    ui.monospace(format!("#{:02X}{:02X}{:02X}", fill_col[0], fill_col[1], fill_col[2]));
                });

                let def_stroke = primary
                    .as_ref()
                    .and_then(|o| o.stroke_rgba)
                    .unwrap_or([15, 23, 42, 255]);
                let mut stroke_col = def_stroke;
                let mut stroke_on = primary.as_ref().is_some_and(|o| o.is_stroked);
                let cur_sw = primary.as_ref().map(|o| o.stroke_width_pt as f64).unwrap_or(1.5);

                ui.horizontal(|ui| {
                    if ui.checkbox(&mut stroke_on, "Stroke").changed() {
                        upd.stroke_enabled = Some(stroke_on);
                        style_dirty = true;
                    }
                    if ui.color_edit_button_srgba_unmultiplied(&mut stroke_col).changed() {
                        upd.stroke_rgba = Some(stroke_col);
                        upd.stroke_enabled = Some(true);
                        style_dirty = true;
                    }
                    let id_sw = ui.scope_id().with("insp_sw");
                    if let Some(next_sw) = figma_number_field(ui, id_sw, "Sw", cur_sw, "pt", 0.1, 64.0, 0.25) {
                        upd.stroke_width_pt = Some(next_sw as f32);
                        upd.stroke_enabled = Some(true);
                        style_dirty = true;
                    }
                });

                if style_dirty {
                    apply_style_to_selection(state, &upd, "Updated object color/stroke");
                }
            }

            // Select Similar & Selection Actions row
            ui.horizontal_wrapped(|ui| {
                ui.small("Select Similar:");
                if primary.as_ref().is_some_and(|o| o.kind == VisualObjectKind::Image) {
                    if ui.small_button("Same Image").clicked() {
                        state.select_similar_objects(SelectSimilarMode::SameImage);
                    }
                    if ui
                        .add_enabled(!state.ocr_in_progress, egui::Button::new("OCR Image Region").small())
                        .clicked()
                    {
                        state.start_ocr_scan(vec![state.active_page], Some([bx, by, bw, bh]));
                    }
                }
                if primary.as_ref().is_some_and(|o| o.kind == VisualObjectKind::Text) {
                    if ui.small_button("Same Text").clicked() {
                        state.select_similar_objects(SelectSimilarMode::SameTextContent);
                    }
                    if ui.small_button("Same Format").clicked() {
                        state.select_similar_objects(SelectSimilarMode::SameTextFormatting);
                    }
                }
                if ui.small_button("Same Color").clicked() {
                    state.select_similar_objects(SelectSimilarMode::SameColor);
                }
            });

            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Embed Link on Selection...").clicked() {
                    open_add_link_for_selection(state);
                }
                if ui.small_button("Scan QR / Barcode").clicked() {
                    trigger_qr_scan_selection(state);
                }
            });

            if let Some(vo) = primary.as_ref().filter(|o| o.kind == VisualObjectKind::Image) {
                ui.separator();
                ui.strong("Raw Image & Extraction");
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Extract Raw...").clicked() {
                        extract_selected_visual_image_dialog(
                            state,
                            vo.object_index,
                            ImageExtractMode::RawOriginal,
                        );
                    }
                    if ui.small_button("Transparent PNG...").clicked() {
                        extract_selected_visual_image_dialog(
                            state,
                            vo.object_index,
                            ImageExtractMode::ProcessedTransparent,
                        );
                    }
                    if ui.small_button("White-BG PNG...").clicked() {
                        extract_selected_visual_image_dialog(
                            state,
                            vo.object_index,
                            ImageExtractMode::ProcessedWhiteBg,
                        );
                    }
                    if ui.small_button("Copy Image").clicked() {
                        copy_visual_image_to_clipboard(state, vo.object_index);
                    }
                });

                // Scanned Glyph Atlas text editing when selected image matches an atlas field
                let active_pg = state.active_page;
                let matching_atlas_idx = state.atlas_fields.iter().position(|af| {
                    af.page_index == active_pg
                        && (af.image_object_index == Some(vo.object_index)
                            || ((af.rect_pt[0] - vo.x_pt).abs() < 12.0
                                && (af.rect_pt[1] - vo.y_pt).abs() < 12.0))
                });
                if let Some(af_idx) = matching_atlas_idx {
                    ui.separator();
                    ui.strong("Scanned Glyph Atlas Text Editor");
                    let atlas_id = state.atlas_fields[af_idx].atlas_id;
                    let mut draft = state.atlas_fields[af_idx].text.clone();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut draft)
                                .desired_width(ui.available_width()),
                        )
                        .changed()
                    {
                        state.atlas_fields[af_idx].text = draft.clone();
                    }
                    if ui.button("Apply with Scanned Glyphs").clicked() {
                        if let Some(atlas) = state.glyph_atlases.iter().find(|a| a.id == atlas_id).cloned()
                            && let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone())
                        {
                            let target_h = ((vo.height_pt / 72.0) * state.ocr_dpi as f64).round().clamp(16.0, 420.0) as u32;
                            if let Some((png_bytes, tw_px, th_px)) =
                                render_atlas_text_to_png(&atlas, &draft, target_h)
                            {
                                match state.renderer.replace_image_object(
                                    &bytes,
                                    active_pg,
                                    vo.object_index,
                                    &png_bytes,
                                ) {
                                    Ok(nb) => {
                                        let ratio = (tw_px as f64 / th_px.max(1) as f64).max(0.2);
                                        let new_w = (vo.height_pt.max(6.0) * ratio).max(4.0);
                                        let final_bytes = state
                                            .renderer
                                            .transform_page_objects(
                                                &nb,
                                                active_pg,
                                                &[vo.object_index],
                                                ObjectTransform::SetBounds {
                                                    x_pt: vo.x_pt,
                                                    y_pt: vo.y_pt,
                                                    width_pt: new_w,
                                                    height_pt: vo.height_pt,
                                                },
                                            )
                                            .unwrap_or(nb);
                                        state.atlas_fields[af_idx].rect_pt[2] = new_w;
                                        state.apply_pdfium_mutation(
                                            format!("Edited scanned atlas field -> \"{draft}\""),
                                            final_bytes,
                                        );
                                    }
                                    Err(e) => state.log(format!("Atlas replace failed: {e}")),
                                }
                            } else {
                                state.log("Atlas compose failed: no matching glyph sprites.");
                            }
                        }
                    }
                }
            }

            // Typography section when primary selection is Text
            if let Some(vo) = primary.as_ref().filter(|o| o.kind == VisualObjectKind::Text) {
                ui.separator();
                ui.strong("Typography & Text");
                ui.small(format!(
                    "Font: {}{}",
                    vo.font_name.as_deref().unwrap_or("Unknown"),
                    if vo.has_embedded_font { " [Embedded]" } else { "" }
                ));
                let cur_sz = vo.font_size_pt.unwrap_or(12.0) as f64;
                let id_fsz = ui.scope_id().with("insp_font_sz");
                if let Some(next_sz) = figma_number_field(ui, id_fsz, "Sz", cur_sz, "pt", 4.0, 240.0, 0.5) {
                    apply_style_to_selection(
                        state,
                        &ObjectStyleUpdate {
                            font_size_pt: Some(next_sz as f32),
                            ..Default::default()
                        },
                        &format!("Set font size {:.1}pt", next_sz),
                    );
                }

                // Grouped Font Switcher (Document / Scanned & Generated / Machine Styles)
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
                let cur_font = vo.font_name.clone().unwrap_or_else(|| "Helvetica".into());
                if let Some(choice) =
                    show_grouped_font_picker(ui, "change_text_font_combo", state, &cur_font)
                {
                    if let Some(pdf_bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) {
                        match state.renderer.change_text_objects_font(
                            &pdf_bytes,
                            state.active_page,
                            &text_ids,
                            &choice.family,
                            choice.ttf_bytes.as_deref(),
                        ) {
                            Ok(nb) => state.apply_pdfium_mutation(
                                format!("Changed font to '{}' ({})", choice.family, choice.style_label),
                                nb,
                            ),
                            Err(e) => state.log(format!("Font change failed: {e}")),
                        }
                    }
                }

                ui.horizontal(|ui| {
                    if ui.small_button("Copy Style").clicked() {
                        copy_text_formatting(state);
                    }
                    if state.copied_text_style.is_some() && ui.small_button("Paste Style").clicked() {
                        paste_text_formatting(state);
                    }
                });
                ui.text_edit_multiline(&mut state.edit_text_buffer);
                if ui.button("Apply (Original Font)").clicked() {
                    commit_inline_text_edit(state);
                }
                if let Some(notice) = &state.missing_glyph_notice {
                    ui.colored_label(egui::Color32::from_rgb(245, 158, 11), notice);
                }
            }
            ui.separator();
        }

        // Vector Shape Defaults (also shown whenever AddShape tool is active!)
        if state.active_tool == ActiveTool::AddShape {
            ui.strong("New Shape Settings");
            ui.horizontal_wrapped(|ui| {
                ui.label("Type:");
                for &k in ShapeKind::all() {
                    ui.selectable_value(&mut state.active_shape_kind, k, k.label());
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut state.shape_fill_enabled, "Fill");
                ui.color_edit_button_srgba_unmultiplied(&mut state.shape_fill_rgba);
                ui.checkbox(&mut state.shape_stroke_enabled, "Stroke");
                ui.color_edit_button_srgba_unmultiplied(&mut state.shape_stroke_rgba);
                ui.add(egui::DragValue::new(&mut state.shape_stroke_width).speed(0.2).range(0.5..=24.0).suffix("pt"));
            });
            if state.active_shape_kind == ShapeKind::RoundedRect {
                ui.horizontal(|ui| {
                    ui.label("Corner radius:");
                    ui.add(
                        egui::DragValue::new(&mut state.shape_corner_radius)
                            .speed(0.25)
                            .range(0.0..=64.0)
                            .suffix("pt"),
                    );
                });
            }
            ui.separator();
        }

    if let Some(ti) = state.selected_text_idx {
        if state.selected_visual_object().is_none_or(|vo| vo.kind != VisualObjectKind::Text) {
            if let Some(run) = state.page_text_runs.get(ti).cloned() {
                ui.strong(format!("Text Run #{ti}"));
                ui.small(format!(
                    "Font: {} ({:.1}pt) @ ({:.1}, {:.1})",
                    run.font_name, run.font_size, run.x_pt, run.y_pt
                ));
                ui.add_space(4.0);
                ui.text_edit_multiline(&mut state.edit_text_buffer);
                if ui.button("Apply Text Edit").clicked() {
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    let new_text = state.edit_text_buffer.clone();
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        if edit_text_run(doc, page, ti, &new_text).is_ok() {
                            state.missing_glyph_notice = None;
                            state.commit_mutation(format!("Edited text run #{ti}"), before);
                            state.active_tool = ActiveTool::Select;
                        }
                    }
                }
                ui.separator();
            }
        }
    }

    if let Some(ii) = state.selected_image_idx {
        if let Some(im) = state.page_images.get(ii).cloned() {
            ui.strong(format!("Image: {}", im.xobject_name));
            ui.small(format!(
                "{}x{}px | {} | {} | {:?}",
                im.pixel_width, im.pixel_height, im.color_space, im.filter, im.original_format
            ));
            if let Some(bb) = im.bbox_pt {
                let mut x = bb[0];
                let mut y = bb[1];
                let mut w = bb[2];
                let mut h = bb[3];
                let mut rot = 0.0f64;
                egui::Grid::new("img_transform_grid").num_columns(2).show(ui, |ui| {
                    ui.label("X (pt):");
                    ui.add(egui::DragValue::new(&mut x).speed(1.0));
                    ui.end_row();
                    ui.label("Y (pt):");
                    ui.add(egui::DragValue::new(&mut y).speed(1.0));
                    ui.end_row();
                    ui.label("Width (pt):");
                    ui.add(egui::DragValue::new(&mut w).speed(1.0).range(1.0..=5000.0));
                    ui.end_row();
                    ui.label("Height (pt):");
                    ui.add(egui::DragValue::new(&mut h).speed(1.0).range(1.0..=5000.0));
                    ui.end_row();
                    ui.label("Rotate (°):");
                    ui.add(egui::DragValue::new(&mut rot).speed(1.0).range(-360.0..=360.0));
                    ui.end_row();
                });

                ui.horizontal_wrapped(|ui| {
                    if ui.button("Re-place / Transform").clicked() {
                        state.ensure_core_synced();
                        if let Some(doc) = state.handle.as_ref().and_then(|h| h.doc()) {
                            if let Ok(ext) = extract_image_original(doc, im.object_id) {
                                let before = state.snapshot_before_mutation();
                                let page = state.active_page;
                                let name = im.xobject_name.clone();
                                if let Some(doc_mut) = state.handle.as_mut().and_then(|hh| hh.doc_mut()) {
                                    let _ = remove_image_from_page(doc_mut, page, &name);
                                    if add_image_to_page(
                                        doc_mut,
                                        page,
                                        &ext.bytes,
                                        ImagePlacement {
                                            x_pt: x,
                                            y_pt: y,
                                            width_pt: w,
                                            height_pt: h,
                                            rotation_deg: rot,
                                        },
                                    )
                                    .is_ok()
                                    {
                                        state.commit_mutation(format!("Transformed image {name}"), before);
                                        state.active_tool = ActiveTool::Select;
                                    }
                                }
                            }
                        }
                    }
                    if ui.button("Copy Image").clicked() {
                        copy_image_to_clipboard(state, im.object_id);
                    }
                    if ui.button("Extract Original...").clicked() {
                        extract_image_dialog(state, im.object_id, &im.xobject_name);
                    }
                    if ui.button("Remove").clicked() {
                        let before = state.snapshot_before_mutation();
                        let page = state.active_page;
                        let name = im.xobject_name.clone();
                        if let Some(doc) = state.handle.as_mut().and_then(|hh| hh.doc_mut()) {
                            if remove_image_from_page(doc, page, &name).unwrap_or(false) {
                                state.commit_mutation(format!("Removed image {name}"), before);
                            }
                        }
                    }
                });
            }
            ui.separator();
        }
    }

    if let Some(vi) = state.selected_vector_idx {
        if let Some(vec_obj) = state.page_vectors.get(vi).cloned() {
            ui.strong(format!("Vector Object #{vi}"));
            ui.small(format!(
                "BBox: ({:.1}, {:.1}) {:.1}x{:.1}pt | {} segments",
                vec_obj.bbox_pt[0],
                vec_obj.bbox_pt[1],
                vec_obj.bbox_pt[2],
                vec_obj.bbox_pt[3],
                vec_obj.segments.len()
            ));
            let ph = state
                .handle
                .as_ref()
                .and_then(|h| h.pages.get(state.active_page))
                .map(|p| (p.media_box[3] - p.media_box[1]).abs())
                .unwrap_or(792.0);
            let svg = export_vector_to_svg(&vec_obj, ph);
            ui.horizontal(|ui| {
                if ui.button("Copy SVG").clicked() {
                    copy_text_to_clipboard(state, &svg, "SVG");
                }
                if ui.button("Save .svg...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("SVG", &["svg"])
                        .set_file_name(&format!("vector_{vi}.svg"))
                        .save_file()
                    {
                        let _ = atomic_write(&path, svg.as_bytes());
                        state.log(format!("Saved SVG to {}", path.display()));
                    }
                }
            });
            ui.separator();
        }
    }

    ui.strong("Quick Text Box Settings");
    ui.horizontal(|ui| {
        ui.label("Text:");
        ui.text_edit_singleline(&mut state.textbox_draft);
    });
    ui.horizontal(|ui| {
        ui.label("Font:");
        egui::ComboBox::from_id_salt("tb_font_sel")
            .selected_text(&state.textbox_font)
            .show_ui(ui, |ui| {
                for f in ["Helvetica", "Times-Roman", "Courier"] {
                    ui.selectable_value(&mut state.textbox_font, f.to_string(), f);
                }
            });
        ui.add(egui::DragValue::new(&mut state.textbox_size).range(6.0..=96.0).suffix("pt"));
    });
    ui.small("Tip: Switch to 'Text Box' tool and click anywhere on the page to place.");
    });
}

pub fn show_objects_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("No document open.");
        return;
    }
    state.ensure_panel_inspection_synced(false);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.strong(format!("Images ({})", state.page_images.len()));
            if ui.small_button("+ Add Image...").clicked() {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file()
                {
                    if let Ok(bytes) = std::fs::read(&p) {
                        let placement = fit_image_placement(&bytes, 72.0, 400.0, 180.0, false);
                        let before = state.snapshot_before_mutation();
                        let page = state.active_page;
                        if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                            if add_image_to_page(doc, page, &bytes, placement).is_ok() {
                                state.commit_mutation(format!("Added image {}", p.display()), before);
                                state.active_tool = ActiveTool::Select;
                            }
                        }
                    }
                }
            }
        });

        let images = state.page_images.clone();
        for (i, im) in images.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        state.selected_image_idx == Some(i),
                        format!("{} ({}x{} {:?})", im.xobject_name, im.pixel_width, im.pixel_height, im.original_format),
                    )
                    .clicked()
                {
                    state.selected_image_idx = Some(i);
                }
                if ui.small_button("Copy").clicked() {
                    copy_image_to_clipboard(state, im.object_id);
                }
                if ui.small_button("Extract").clicked() {
                    extract_image_dialog(state, im.object_id, &im.xobject_name);
                }
            });
        }

        ui.separator();
        ui.strong(format!("Vector Objects ({})", state.page_vectors.len()));
        let ph = state
            .handle
            .as_ref()
            .and_then(|h| h.pages.get(state.active_page))
            .map(|p| (p.media_box[3] - p.media_box[1]).abs())
            .unwrap_or(792.0);
        let vectors = state.page_vectors.clone();
        for (i, v) in vectors.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        state.selected_vector_idx == Some(i),
                        format!("Vec #{i} ({:.0}x{:.0}pt)", v.bbox_pt[2], v.bbox_pt[3]),
                    )
                    .clicked()
                {
                    state.selected_vector_idx = Some(i);
                }
                if ui.small_button("Copy SVG").clicked() {
                    let svg = export_vector_to_svg(v, ph);
                    copy_text_to_clipboard(state, &svg, "SVG");
                }
                if ui.small_button("Save SVG").clicked() {
                    let svg = export_vector_to_svg(v, ph);
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("SVG", &["svg"])
                        .set_file_name(&format!("vector_{i}.svg"))
                        .save_file()
                    {
                        let _ = atomic_write(&path, svg.as_bytes());
                        state.log(format!("Saved SVG to {}", path.display()));
                    }
                }
            });
        }

        ui.separator();
        ui.strong(format!("Text Runs ({})", state.page_text_runs.len()));
        let runs = state.page_text_runs.clone();
        for (i, r) in runs.iter().enumerate() {
            let preview: String = r.text.chars().take(42).collect();
            if ui
                .selectable_label(state.selected_text_idx == Some(i), format!("[{i}] {preview}"))
                .clicked()
            {
                state.selected_text_idx = Some(i);
                state.edit_text_buffer = r.text.clone();
                state.focus_panel(pede_ef_plugin_api::PanelId::Inspector);
            }
        }
    });
}

fn extract_image_dialog(state: &mut AppState, object_id: (u32, u16), name: &str) {
    state.ensure_core_synced();
    let Some(doc) = state.handle.as_ref().and_then(|h| h.doc()) else {
        return;
    };
    match extract_image_original(doc, object_id) {
        Ok(ext) => {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name(&format!("{name}.{}", ext.extension))
                .save_file()
            {
                let _ = atomic_write(&path, &ext.bytes);
                state.log(format!(
                    "Extracted original {} ({} bytes) to {}",
                    ext.extension.to_uppercase(),
                    ext.bytes.len(),
                    path.display()
                ));
            }
        }
        Err(e) => state.log(format!("Extract failed: {e}")),
    }
}
