use crate::state::AppState;
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_core::ops::page_dimensions_pt;
use pede_ef_core::ops::watermark::{
    apply_watermark, compute_watermark_positions, WatermarkAnchor, WatermarkSource, WatermarkSpec,
    WatermarkTiling,
};

pub fn show_watermark_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_watermark_modal {
        return;
    }

    let mut open = state.show_watermark_modal;
    let total_pages = state.page_count();
    let accent = to_color32(&state.theme.active.colors.accent);
    let border_col = to_color32(&state.theme.active.colors.border_strong);

    egui::Window::new("Add Customizable Watermark")
        .open(&mut open)
        .default_width(780.0)
        .default_height(500.0)
        .resizable(true)
        .show(ctx, |ui| {
            if total_pages == 0 {
                ui.label("Open a PDF before applying a watermark.");
                return;
            }

            ui.columns(2, |cols| {
                // LEFT: Controls
                egui::ScrollArea::vertical()
                    .id_salt("watermark_controls")
                    .show(&mut cols[0], |ui| {
                        ui.strong("Watermark Source");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut state.wm_is_image, false, "Text Watermark");
                            ui.radio_value(&mut state.wm_is_image, true, "Image Watermark");
                        });

                        if !state.wm_is_image {
                            ui.horizontal(|ui| {
                                ui.label("Text:");
                                ui.text_edit_singleline(&mut state.wm_text);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Font:");
                                egui::ComboBox::from_id_salt("wm_font_combo")
                                    .selected_text(&state.wm_font)
                                    .show_ui(ui, |ui| {
                                        for f in [
                                            "Helvetica-Bold",
                                            "Helvetica",
                                            "Times-Bold",
                                            "Times-Roman",
                                            "Courier-Bold",
                                        ] {
                                            ui.selectable_value(&mut state.wm_font, f.into(), f);
                                        }
                                    });
                                ui.add(
                                    egui::DragValue::new(&mut state.wm_size_pt)
                                        .range(8.0..=180.0)
                                        .suffix(" pt"),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label("Color:");
                                let mut srgb = [
                                    state.wm_color_rgb[0],
                                    state.wm_color_rgb[1],
                                    state.wm_color_rgb[2],
                                    255,
                                ];
                                if ui.color_edit_button_srgba_unmultiplied(&mut srgb).changed() {
                                    state.wm_color_rgb = [srgb[0], srgb[1], srgb[2]];
                                }
                                ui.monospace(format!(
                                    "#{:02X}{:02X}{:02X}",
                                    srgb[0], srgb[1], srgb[2]
                                ));
                            });
                        } else {
                            ui.horizontal(|ui| {
                                if ui.button("Choose Image...").clicked() {
                                    if let Some(p) = rfd::FileDialog::new()
                                        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                                        .pick_file()
                                    {
                                        if let Ok(bytes) = std::fs::read(&p) {
                                            state.wm_image_bytes = Some(bytes);
                                            state.wm_image_name = p
                                                .file_name()
                                                .map(|n| n.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| "image".into());
                                        }
                                    }
                                }
                                if state.wm_image_bytes.is_some() {
                                    ui.small(&state.wm_image_name);
                                } else {
                                    ui.weak("No image chosen yet");
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Base Width:");
                                ui.add(
                                    egui::DragValue::new(&mut state.wm_image_width_pt)
                                        .range(20.0..=1200.0)
                                        .suffix(" pt"),
                                );
                            });
                        }

                        ui.separator();
                        ui.strong("Scale, Rotation & Opacity");
                        ui.horizontal(|ui| {
                            ui.label("Scale:");
                            ui.add(egui::Slider::new(&mut state.wm_scale, 0.2..=4.0).suffix("×"));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Angle:");
                            ui.add(
                                egui::Slider::new(&mut state.wm_angle_deg, -180.0..=180.0)
                                    .suffix("°"),
                            );
                        });
                        ui.horizontal(|ui| {
                            for preset in [-45.0_f32, 0.0, 35.0, 45.0, 90.0] {
                                if ui.small_button(format!("{preset:.0}°")).clicked() {
                                    state.wm_angle_deg = preset;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Opacity:");
                            ui.add(egui::Slider::new(&mut state.wm_opacity, 0.05..=1.0));
                        });

                        ui.separator();
                        ui.strong("Tiling & Placement");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut state.wm_tiled, false, "Single Watermark");
                            ui.radio_value(&mut state.wm_tiled, true, "Tiled Grid");
                        });

                        if !state.wm_tiled {
                            ui.horizontal(|ui| {
                                ui.label("Anchor:");
                                egui::ComboBox::from_id_salt("wm_anchor_combo")
                                    .selected_text(format!("{:?}", state.wm_anchor))
                                    .show_ui(ui, |ui| {
                                        for a in [
                                            WatermarkAnchor::Center,
                                            WatermarkAnchor::TopLeft,
                                            WatermarkAnchor::TopRight,
                                            WatermarkAnchor::BottomLeft,
                                            WatermarkAnchor::BottomRight,
                                        ] {
                                            ui.selectable_value(&mut state.wm_anchor, a, format!("{a:?}"));
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Offset X:");
                                ui.add(egui::DragValue::new(&mut state.wm_offset_x_pt).suffix(" pt"));
                                ui.label("Y:");
                                ui.add(egui::DragValue::new(&mut state.wm_offset_y_pt).suffix(" pt"));
                            });
                        } else {
                            ui.horizontal(|ui| {
                                ui.label("H Step:");
                                ui.add(
                                    egui::DragValue::new(&mut state.wm_gap_x_pt)
                                        .range(40.0..=900.0)
                                        .suffix(" pt"),
                                );
                                ui.label("V Step:");
                                ui.add(
                                    egui::DragValue::new(&mut state.wm_gap_y_pt)
                                        .range(40.0..=900.0)
                                        .suffix(" pt"),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut state.wm_stagger, "Stagger alternate rows");
                                ui.label("Margin:");
                                ui.add(
                                    egui::DragValue::new(&mut state.wm_margin_pt)
                                        .range(0.0..=200.0)
                                        .suffix(" pt"),
                                );
                            });
                        }

                        ui.separator();
                        ui.strong("Layer Order & Target Pages");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut state.wm_behind, false, "Over Page Content");
                            ui.radio_value(&mut state.wm_behind, true, "Behind Content");
                        });
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut state.wm_scope, 0, "Current Page");
                            ui.radio_value(&mut state.wm_scope, 1, "Selected Pages");
                            ui.radio_value(&mut state.wm_scope, 2, "All Pages");
                        });
                    });

                // RIGHT: Live Watermark Preview + Apply
                cols[1].vertical(|ui| {
                    ui.strong("Live Page Watermark Preview");
                    let (pw_pt, ph_pt) = if state.visual_layout.width_pt > 1.0 {
                        (state.visual_layout.width_pt, state.visual_layout.height_pt)
                    } else {
                        state
                            .handle
                            .as_ref()
                            .and_then(|h| h.doc())
                            .and_then(|d| page_dimensions_pt(d, state.active_page).ok())
                            .unwrap_or((595.28, 841.89))
                    };

                    let avail = ui.available_rect_before_wrap();
                    let box_rect = egui::Rect::from_min_max(
                        avail.min,
                        egui::pos2(avail.max.x, (avail.max.y - 44.0).max(avail.min.y + 120.0)),
                    );
                    let _ = ui.allocate_rect(box_rect, egui::Sense::hover());
                    let painter = ui.painter_at(box_rect);
                    painter.rect_filled(box_rect, 4.0, to_color32(&state.theme.active.colors.canvas_bg));

                    let scale_px = ((box_rect.width() - 28.0).max(40.0) / pw_pt as f32)
                        .min((box_rect.height() - 28.0).max(40.0) / ph_pt as f32);
                    let page_rect = egui::Rect::from_center_size(
                        box_rect.center(),
                        egui::vec2(pw_pt as f32 * scale_px, ph_pt as f32 * scale_px),
                    );
                    painter.rect_filled(page_rect, 0.0, egui::Color32::WHITE);
                    painter.rect_stroke(
                        page_rect,
                        0.0,
                        egui::Stroke::new(1.2, border_col),
                        egui::StrokeKind::Outside,
                    );

                    let tiling = if state.wm_tiled {
                        WatermarkTiling::Grid {
                            gap_x_pt: state.wm_gap_x_pt,
                            gap_y_pt: state.wm_gap_y_pt,
                            stagger_rows: state.wm_stagger,
                            margin_pt: state.wm_margin_pt,
                        }
                    } else {
                        WatermarkTiling::Single {
                            anchor: state.wm_anchor,
                            offset_x_pt: state.wm_offset_x_pt,
                            offset_y_pt: state.wm_offset_y_pt,
                        }
                    };
                    let positions = compute_watermark_positions(pw_pt, ph_pt, &tiling);
                    let alpha = (state.wm_opacity * 255.0).round().clamp(16.0, 255.0) as u8;
                    let col = egui::Color32::from_rgba_unmultiplied(
                        state.wm_color_rgb[0],
                        state.wm_color_rgb[1],
                        state.wm_color_rgb[2],
                        alpha,
                    );
                    let clipped = painter.with_clip_rect(page_rect);
                    let rad = (-state.wm_angle_deg).to_radians();
                    for (px_pt, py_pt) in &positions {
                        let sx = page_rect.min.x + (*px_pt as f32) * scale_px;
                        let sy = page_rect.min.y + ((ph_pt - *py_pt) as f32) * scale_px;
                        let pt = egui::pos2(sx, sy);
                        let lbl = if state.wm_is_image {
                            "[IMG WATERMARK]".to_string()
                        } else {
                            state.wm_text.clone()
                        };
                        let font_px = if state.wm_is_image {
                            (18.0 * state.wm_scale * scale_px * 2.0).clamp(8.0, 48.0)
                        } else {
                            (state.wm_size_pt as f32 * state.wm_scale * scale_px).clamp(6.0, 72.0)
                        };
                        // Draw small rotated marker / axis + text preview
                        let half = (font_px * 1.4).max(14.0);
                        let dx = half * rad.cos();
                        let dy = half * rad.sin();
                        clipped.line_segment(
                            [egui::pos2(pt.x - dx, pt.y - dy), egui::pos2(pt.x + dx, pt.y + dy)],
                            egui::Stroke::new(1.0, col),
                        );
                        clipped.text(
                            pt,
                            egui::Align2::CENTER_CENTER,
                            lbl,
                            egui::FontId::proportional(font_px),
                            col,
                        );
                    }
                    painter.text(
                        page_rect.left_bottom() + egui::vec2(6.0, -6.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("{} instance(s)/page | {:.0}°", positions.len(), state.wm_angle_deg),
                        egui::FontId::monospace(10.0),
                        accent,
                    );

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let can_apply =
                            !state.wm_is_image && !state.wm_text.trim().is_empty()
                                || state.wm_is_image && state.wm_image_bytes.is_some();
                        if ui
                            .add_enabled(can_apply, egui::Button::new("Apply Watermark"))
                            .clicked()
                        {
                            let target_pages: Vec<usize> = match state.wm_scope {
                                0 => vec![state.active_page],
                                1 => {
                                    if state.selected_pages.is_empty() {
                                        vec![state.active_page]
                                    } else {
                                        state.selected_pages.iter().copied().collect()
                                    }
                                }
                                _ => (0..total_pages).collect(),
                            };
                            let source = if state.wm_is_image {
                                WatermarkSource::Image {
                                    image_bytes: state.wm_image_bytes.clone().unwrap_or_default(),
                                    base_width_pt: state.wm_image_width_pt,
                                }
                            } else {
                                WatermarkSource::Text {
                                    text: state.wm_text.clone(),
                                    font_name: state.wm_font.clone(),
                                    font_size_pt: state.wm_size_pt,
                                    color_rgb: state.wm_color_rgb,
                                }
                            };
                            let spec = WatermarkSpec {
                                source,
                                scale: state.wm_scale as f64,
                                angle_deg: state.wm_angle_deg as f64,
                                opacity: state.wm_opacity as f64,
                                tiling,
                                behind_content: state.wm_behind,
                            };
                            let before = state.snapshot_before_mutation();
                            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                                match apply_watermark(doc, &target_pages, &spec) {
                                    Ok(cnt) => {
                                        state.commit_mutation(
                                            format!("Applied watermark to {cnt} page(s)"),
                                            before,
                                        );
                                        state.show_watermark_modal = false;
                                    }
                                    Err(e) => state.log(format!("Watermark failed: {e}")),
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            state.show_watermark_modal = false;
                        }
                    });
                });
            });
        });

    if !open {
        state.show_watermark_modal = false;
    }
}
