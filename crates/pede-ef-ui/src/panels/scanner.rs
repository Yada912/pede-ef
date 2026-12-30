use crate::icons::{danger_icon_button, small_icon_button, IconKind};
use crate::state::AppState;
use crate::theme::to_color32;
use crate::webcam::{WebcamResolutionPreset, WebcamSession};
use crate::widgets::{panel_empty_state, panel_section_card, panel_sub_header, panel_toolbar_bar};
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, TextureOptions,
    Vec2,
};
use image::{imageops::flip_horizontal, DynamicImage, RgbaImage};
use pede_ef_core::ops::codes::scan_codes_in_image;
use pede_ef_core::ops::images::insert_images_as_pages;
use pede_ef_core::ops::merge::{merge_pdfs, MergeInput};
use pede_ef_core::ops::pages::PaperSize;
use pede_ef_core::ops::scan::{
    average_aligned_frames, detect_document_quad, downsample_luma_thumb,
    effective_paper_for_image, frame_motion_score, frame_sharpness_score, process_scan_frame,
    render_scan_preview, smooth_quad, ScanFilterPreset, ScanProcessOptions, ScanQuad,
};
use pede_ef_core::ops::export::save_document_to_bytes;
use pede_ef_core::PdfDocumentHandle;
use pede_ef_plugin_api::PanelId;
use std::time::{Duration, Instant};

const STEADY_HOLD_SECS: f32 = 1.2;
const AUTO_CAPTURE_COOLDOWN_SECS: f32 = 2.4;
const STEADY_MOTION_THRESHOLD: f32 = 0.014;

pub fn show_scanner_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let success_col = to_color32(&state.theme.active.colors.success);
    let warning_col = to_color32(&state.theme.active.colors.warning);
    let danger_col = to_color32(&state.theme.active.colors.danger);
    let surface_bg = to_color32(&state.theme.active.colors.surface_bg);
    let border_col = to_color32(&state.theme.active.colors.border);
    let selection_fill = to_color32(&state.theme.active.colors.selection_fill);

    if !state.scanner_state.devices_scanned {
        state.scanner_state.refresh_devices();
    }

    poll_camera_frames(ui.ctx(), state);

    // 1. Top Toolbar Bar (Device, Start/Stop, Resolution, Import Photo)
    panel_toolbar_bar(ui, |ui| {
        let dev_count = state.scanner_state.devices.len();
        let selected_label = state
            .scanner_state
            .devices
            .get(state.scanner_state.selected_device)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| {
                if dev_count == 0 {
                    "No camera detected".to_string()
                } else {
                    "Select Camera".to_string()
                }
            });

        egui::ComboBox::from_id_salt("scanner_device_combo")
            .selected_text(selected_label)
            .width(150.0)
            .show_ui(ui, |ui| {
                for idx in 0..state.scanner_state.devices.len() {
                    let name = state.scanner_state.devices[idx].name.clone();
                    if ui
                        .selectable_value(&mut state.scanner_state.selected_device, idx, &name)
                        .clicked()
                        && state.scanner_state.is_streaming()
                    {
                        restart_camera(ui.ctx(), state);
                    }
                }
            });

        if ui
            .button("Refresh")
            .on_hover_text("Rescan connected webcams")
            .clicked()
        {
            state.scanner_state.refresh_devices();
        }

        let streaming = state.scanner_state.is_streaming();
        let cam_btn = small_icon_button(
            ui,
            IconKind::Camera,
            if streaming { "Stop Camera" } else { "Start Camera" },
            streaming,
            accent,
            if streaming {
                "Stop live webcam capture and release hardware"
            } else {
                "Start live webcam feed"
            },
        );
        if cam_btn.clicked() {
            if streaming {
                state.scanner_state.stop_camera();
            } else {
                start_camera(ui.ctx(), state);
            }
        }

        if streaming {
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter()
                .circle_filled(dot_rect.center(), 4.0, success_col);
            if let Some((w, h)) = state
                .scanner_state
                .session
                .as_ref()
                .and_then(|s| s.actual_resolution())
            {
                ui.small(format!("{w}x{h}"));
            }
        }

        ui.separator();

        let prev_res = state.scanner_state.resolution;
        egui::ComboBox::from_id_salt("scanner_res_combo")
            .selected_text(state.scanner_state.resolution.label())
            .width(105.0)
            .show_ui(ui, |ui| {
                for &res in WebcamResolutionPreset::all() {
                    ui.selectable_value(&mut state.scanner_state.resolution, res, res.label());
                }
            });
        if state.scanner_state.resolution != prev_res && state.scanner_state.is_streaming() {
            restart_camera(ui.ctx(), state);
        }

        if small_icon_button(
            ui,
            IconKind::AddImage,
            "Import Photo",
            false,
            accent,
            "Load an image file (phone photo / scan) into the staging tray",
        )
        .clicked()
        {
            import_photo_dialog(state);
        }
    });

    if let Some(err) = state.scanner_state.status_error.clone() {
        panel_section_card(ui, "", |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(danger_col, err);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Dismiss").clicked() {
                        state.scanner_state.status_error = None;
                    }
                });
            });
        });
    }

    // Spacebar quick-capture when live camera is running and no text field holds focus
    let can_space_capture = state.scanner_state.selected_staged_idx.is_none()
        && state.scanner_state.latest_raw_frame.is_some()
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.key_pressed(egui::Key::Space));
    if can_space_capture {
        capture_current_live_frame(state);
    }

    // 2. Viewfinder / Staged Page Interactive Crop Card
    let inspecting_idx = state
        .scanner_state
        .selected_staged_idx
        .filter(|&i| i < state.scanner_state.staged_pages.len());

    let card_title = if let Some(idx) = inspecting_idx {
        format!(
            "Editing Staged Page #{} ({})",
            idx + 1,
            state.scanner_state.staged_pages[idx].label
        )
    } else {
        "Live Camera Viewfinder".to_string()
    };

    panel_section_card(ui, &card_title, |ui| {
        ui.horizontal_wrapped(|ui| {
            if inspecting_idx.is_some()
                && ui
                    .button("Back to Live Camera")
                    .on_hover_text("Return viewfinder to live webcam feed")
                    .clicked()
            {
                state.scanner_state.selected_staged_idx = None;
            }
            if ui
                .selectable_label(
                    !state.scanner_state.preview_enhanced_live,
                    "Crop Corners",
                )
                .on_hover_text("Drag 4 corner handles on the raw image")
                .clicked()
            {
                state.scanner_state.preview_enhanced_live = false;
                mark_active_dirty(state, inspecting_idx);
            }
            if ui
                .selectable_label(
                    state.scanner_state.preview_enhanced_live,
                    "Enhanced Preview",
                )
                .on_hover_text("Preview final deskewed & denoised CamScanner output")
                .clicked()
            {
                state.scanner_state.preview_enhanced_live = true;
                mark_active_dirty(state, inspecting_idx);
            }
            if inspecting_idx.is_some() && !state.scanner_state.preview_enhanced_live {
                panel_sub_header(ui, "Drag the 4 corner handles to deskew and crop.");
            }
        });
        ui.add_space(4.0);

        show_viewfinder_stage(
            ui,
            state,
            inspecting_idx,
            accent,
            success_col,
            warning_col,
            surface_bg,
            border_col,
            selection_fill,
        );

        ui.add_space(6.0);

        // Compact viewfinder action controls
        ui.horizontal_wrapped(|ui| {
            let has_live = state.scanner_state.latest_raw_frame.is_some();
            if inspecting_idx.is_none() {
                let cap_btn = ui.add_enabled(
                    has_live,
                    egui::Button::new("Capture Page (Space)")
                        .fill(if has_live {
                            accent.linear_multiply(0.26)
                        } else {
                            surface_bg
                        })
                        .stroke(Stroke::new(1.0, if has_live { accent } else { border_col })),
                );
                if cap_btn
                    .on_hover_text("Snap current frame into the batch tray below (Spacebar)")
                    .clicked()
                {
                    capture_current_live_frame(state);
                }
            }

            let has_active_img = inspecting_idx.is_some() || has_live;
            if ui
                .add_enabled(has_active_img, egui::Button::new("Auto-Detect"))
                .on_hover_text("Automatically detect document borders in the current image")
                .clicked()
            {
                if inspecting_idx.is_none() {
                    state.scanner_state.manual_quad_override = false;
                }
                run_manual_auto_detect(state, inspecting_idx);
            }

            if inspecting_idx.is_none() {
                let prev_track = state.scanner_state.auto_track_quad;
                ui.toggle_value(&mut state.scanner_state.auto_track_quad, "Auto-Frame")
                    .on_hover_text("Automatically frame document borders live on camera frames");
                if state.scanner_state.auto_track_quad && !prev_track {
                    state.scanner_state.manual_quad_override = false;
                }
            }

            if ui
                .button("Full Frame")
                .on_hover_text("Reset crop corners to full frame")
                .clicked()
            {
                if inspecting_idx.is_none() {
                    state.scanner_state.manual_quad_override = true;
                }
                set_active_quad(state, inspecting_idx, ScanQuad::default_full());
            }

            ui.separator();

            if small_icon_button(
                ui,
                IconKind::FlipH,
                "Mirror",
                active_options(state, inspecting_idx).flip_horizontal,
                accent,
                "Flip image horizontally (fix mirrored laptop webcams)",
            )
            .clicked()
            {
                let opts = active_options_mut(state, inspecting_idx);
                opts.flip_horizontal = !opts.flip_horizontal;
                mark_active_dirty(state, inspecting_idx);
            }

            if small_icon_button(
                ui,
                IconKind::RotateCCW,
                "",
                false,
                accent,
                "Rotate 90 deg counter-clockwise",
            )
            .clicked()
            {
                let opts = active_options_mut(state, inspecting_idx);
                opts.rotation_quarter_turns = (opts.rotation_quarter_turns + 3) % 4;
                mark_active_dirty(state, inspecting_idx);
            }

            if small_icon_button(
                ui,
                IconKind::RotateCW,
                "",
                false,
                accent,
                "Rotate 90 deg clockwise",
            )
            .clicked()
            {
                let opts = active_options_mut(state, inspecting_idx);
                opts.rotation_quarter_turns = (opts.rotation_quarter_turns + 1) % 4;
                mark_active_dirty(state, inspecting_idx);
            }

            ui.toggle_value(&mut state.scanner_state.show_grid, "Grid")
                .on_hover_text("Show rule-of-thirds alignment grid inside crop quad");

            if inspecting_idx.is_none() {
                ui.toggle_value(&mut state.scanner_state.show_position_guide, "Guide")
                    .on_hover_text("Show dotted document positioning frame on live viewfinder");
                if state.scanner_state.show_position_guide {
                    let is_land = state.scanner_state.guide_landscape;
                    if small_icon_button(
                        ui,
                        if is_land {
                            IconKind::Landscape
                        } else {
                            IconKind::Portrait
                        },
                        if is_land { "Landscape" } else { "Portrait" },
                        false,
                        accent,
                        "Toggle dotted guide orientation between Portrait and Landscape",
                    )
                    .clicked()
                    {
                        state.scanner_state.guide_landscape = !is_land;
                    }
                    if ui
                        .button("Snap to Guide")
                        .on_hover_text("Lock crop corners directly to the dotted guide rectangle")
                        .clicked()
                    {
                        let (fw, fh) = state
                            .scanner_state
                            .latest_raw_frame
                            .as_ref()
                            .map(|f| (f.width() as f32, f.height() as f32))
                            .unwrap_or((16.0, 9.0));
                        let nr = compute_guide_norm_rect(
                            fw,
                            fh,
                            state.scanner_state.live_options.paper_size,
                            state.scanner_state.guide_landscape,
                        );
                        state.scanner_state.manual_quad_override = true;
                        set_active_quad(
                            state,
                            None,
                            ScanQuad {
                                corners: [
                                    [nr[0], nr[1]],
                                    [nr[2], nr[1]],
                                    [nr[2], nr[3]],
                                    [nr[0], nr[3]],
                                ],
                            },
                        );
                    }
                }
                ui.toggle_value(&mut state.scanner_state.auto_capture, "Auto-Capture")
                    .on_hover_text("Automatically capture after holding document steady for 1.2s");
            }

            if small_icon_button(
                ui,
                IconKind::QrScan,
                "Scan QR",
                false,
                accent,
                "Decode any QR code or barcode visible in the current frame",
            )
            .clicked()
            {
                scan_qr_from_current(state, inspecting_idx);
            }
        });

        if inspecting_idx.is_none() && state.scanner_state.auto_capture && state.scanner_state.is_streaming() {
            ui.add_space(4.0);
            let prog = state.scanner_state.steady_progress.clamp(0.0, 1.0);
            let bar_col = if prog > 0.85 { success_col } else { accent };
            ui.horizontal(|ui| {
                ui.small("Hold steady:");
                let (bar_rect, _) = ui.allocate_exact_size(
                    Vec2::new((ui.available_width() - 4.0).max(60.0), 6.0),
                    Sense::hover(),
                );
                ui.painter().rect_filled(bar_rect, CornerRadius::same(3), surface_bg);
                if prog > 0.01 {
                    let fill_rect = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new(bar_rect.width() * prog, bar_rect.height()),
                    );
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(3), bar_col);
                }
            });
        }
    });

    // 3. Enhancement & Paper Size Card
    panel_section_card(ui, "Enhancement & Output Format", |ui| {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let cur_filter = active_options(state, inspecting_idx).filter;
            for &preset in ScanFilterPreset::all() {
                let selected = cur_filter == preset;
                if ui.selectable_label(selected, preset.label()).clicked() {
                    active_options_mut(state, inspecting_idx).filter = preset;
                    changed = true;
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Paper:");
            let cur_paper = active_options(state, inspecting_idx).paper_size;
            egui::ComboBox::from_id_salt("scanner_paper_combo")
                .selected_text(paper_label(cur_paper))
                .width(140.0)
                .show_ui(ui, |ui| {
                    for (lbl, val) in [
                        ("A4 (Fit)", Some(PaperSize::A4)),
                        ("Letter (Fit)", Some(PaperSize::Letter)),
                        ("Legal (Fit)", Some(PaperSize::Legal)),
                        ("A5 (Fit)", Some(PaperSize::A5)),
                        ("Auto (Crop Aspect)", None),
                    ] {
                        if ui.selectable_label(cur_paper == val, lbl).clicked() {
                            active_options_mut(state, inspecting_idx).paper_size = val;
                            changed = true;
                        }
                    }
                });

            ui.separator();
            let prev_preview_mode = state.scanner_state.preview_enhanced_live;
            ui.checkbox(
                &mut state.scanner_state.preview_enhanced_live,
                "Preview Deskewed & Filtered",
            )
            .on_hover_text("Toggle between raw corner-edit overlay and enhanced output preview");
            if state.scanner_state.preview_enhanced_live != prev_preview_mode {
                changed = true;
            }
        });

        ui.collapsing("Fine-Tune Image", |ui| {
            ui.checkbox(
                &mut state.scanner_state.multi_frame_denoise,
                "Tripod Denoise Burst (average steady frames — disable if hand-held)",
            );
            let opts = active_options_mut(state, inspecting_idx);
            if ui
                .add(egui::Slider::new(&mut opts.brightness, -0.35..=0.35).text("Brightness"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut opts.contrast, 0.6..=1.8).text("Contrast"))
                .changed()
            {
                changed = true;
            }
            if opts.filter == ScanFilterPreset::BlackAndWhite
                && ui
                    .add(
                        egui::Slider::new(&mut opts.bw_threshold_bias, -0.22..=0.22)
                            .text("B&W Threshold"),
                    )
                    .changed()
            {
                changed = true;
            }
            if opts.filter != ScanFilterPreset::BlackAndWhite
                && ui
                    .add(egui::Slider::new(&mut opts.jpeg_quality, 50..=96).text("JPEG Quality"))
                    .changed()
            {
                changed = true;
            }
            if ui.small_button("Reset Adjustments").clicked() {
                opts.brightness = 0.0;
                opts.contrast = 1.0;
                opts.bw_threshold_bias = 0.0;
                opts.jpeg_quality = 85;
                changed = true;
            }
        });

        if changed {
            mark_active_dirty(state, inspecting_idx);
        }
    });

    // 4. Staged Batch Tray
    let staged_count = state.scanner_state.staged_pages.len();
    panel_section_card(ui, &format!("Staged Batch ({staged_count})"), |ui| {
        if staged_count == 0 {
            panel_empty_state(
                ui,
                "No scanned pages in batch yet",
                "Start Camera and click Capture Page (Space), or Import Photo to queue pages for your PDF.",
            );
            return;
        }

        ui.horizontal(|ui| {
            panel_sub_header(ui, "Click a thumbnail to adjust crop/filter, reorder, or delete.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Clear All").clicked() {
                    state.scanner_state.staged_pages.clear();
                    state.scanner_state.selected_staged_idx = None;
                }
            });
        });
        ui.add_space(4.0);

        ensure_staged_thumbnails(ui.ctx(), state);

        let mut action_select: Option<usize> = None;
        let mut action_swap: Option<(usize, usize)> = None;
        let mut action_rotate: Option<usize> = None;
        let mut action_delete: Option<usize> = None;

        egui::ScrollArea::horizontal()
            .id_salt("scanner_batch_tray_scroll")
            .max_height(155.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for idx in 0..state.scanner_state.staged_pages.len() {
                        let is_sel = state.scanner_state.selected_staged_idx == Some(idx);
                        let card_stroke = if is_sel {
                            Stroke::new(1.6, accent)
                        } else {
                            Stroke::new(1.0, border_col)
                        };
                        let card_fill = if is_sel {
                            selection_fill
                        } else {
                            surface_bg
                        };

                        egui::Frame::NONE
                            .fill(card_fill)
                            .stroke(card_stroke)
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(egui::Margin::same(5))
                            .show(ui, |ui| {
                                ui.set_width(96.0);
                                ui.vertical_centered(|ui| {
                                    let thumb_opt =
                                        state.scanner_state.staged_pages[idx].thumb_tex.clone();
                                    if let Some(tex) = thumb_opt {
                                        let sz = tex.resolution_vec2();
                                        let aspect = (sz.x / sz.y.max(1.0)).clamp(0.4, 2.0);
                                        let draw_sz = if aspect >= 1.0 {
                                            Vec2::new(82.0, (82.0 / aspect).max(36.0))
                                        } else {
                                            Vec2::new((82.0 * aspect).max(36.0), 82.0)
                                        };
                                        let img_resp = ui.add(
                                            egui::Image::new((tex.id(), draw_sz))
                                                .sense(Sense::click()),
                                        );
                                        if img_resp.hovered() {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        if img_resp.clicked() {
                                            action_select = Some(idx);
                                        }
                                    }

                                    let filter_tag = state.scanner_state.staged_pages[idx]
                                        .options
                                        .filter
                                        .label();
                                    ui.small(format!("#{} · {}", idx + 1, filter_tag));

                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        if idx > 0
                                            && small_icon_button(
                                                ui,
                                                IconKind::ChevronLeft,
                                                "",
                                                false,
                                                accent,
                                                "Move earlier",
                                            )
                                            .clicked()
                                        {
                                            action_swap = Some((idx, idx - 1));
                                        }
                                        if idx + 1 < state.scanner_state.staged_pages.len()
                                            && small_icon_button(
                                                ui,
                                                IconKind::ChevronRight,
                                                "",
                                                false,
                                                accent,
                                                "Move later",
                                            )
                                            .clicked()
                                        {
                                            action_swap = Some((idx, idx + 1));
                                        }
                                        if small_icon_button(
                                            ui,
                                            IconKind::RotateCW,
                                            "",
                                            false,
                                            accent,
                                            "Rotate 90 deg CW",
                                        )
                                        .clicked()
                                        {
                                            action_rotate = Some(idx);
                                        }
                                        if danger_icon_button(
                                            ui,
                                            IconKind::Trash,
                                            18.0,
                                            "Remove page from batch",
                                        )
                                        .clicked()
                                        {
                                            action_delete = Some(idx);
                                        }
                                    });
                                });
                            });
                    }
                });
            });

        if let Some(i) = action_select {
            state.scanner_state.selected_staged_idx = Some(i);
            state.scanner_state.preview_enhanced_live = true;
            state.scanner_state.staged_pages[i].preview_dirty = true;
        }
        if let Some((a, b)) = action_swap {
            state.scanner_state.staged_pages.swap(a, b);
            if state.scanner_state.selected_staged_idx == Some(a) {
                state.scanner_state.selected_staged_idx = Some(b);
            } else if state.scanner_state.selected_staged_idx == Some(b) {
                state.scanner_state.selected_staged_idx = Some(a);
            }
        }
        if let Some(i) = action_rotate {
            if let Some(p) = state.scanner_state.staged_pages.get_mut(i) {
                p.options.rotation_quarter_turns = (p.options.rotation_quarter_turns + 1) % 4;
                p.preview_dirty = true;
            }
        }
        if let Some(i) = action_delete {
            state.scanner_state.staged_pages.remove(i);
            if let Some(sel) = state.scanner_state.selected_staged_idx {
                if sel == i {
                    state.scanner_state.selected_staged_idx = None;
                } else if sel > i {
                    state.scanner_state.selected_staged_idx = Some(sel - 1);
                }
            }
        }
    });

    // 5. Commit to PDF Card
    panel_section_card(ui, "Save to PDF", |ui| {
        let has_doc = state.handle.is_some();
        if !has_doc && state.scanner_state.insert_target != 2 {
            state.scanner_state.insert_target = 2;
        }

        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                has_doc,
                egui::RadioButton::new(
                    state.scanner_state.insert_target == 0,
                    "Append to Active PDF",
                ),
            )
            .clicked()
            .then(|| state.scanner_state.insert_target = 0);

            ui.add_enabled(
                has_doc,
                egui::RadioButton::new(
                    state.scanner_state.insert_target == 1,
                    "After Current Page",
                ),
            )
            .clicked()
            .then(|| state.scanner_state.insert_target = 1);

            if ui
                .radio(state.scanner_state.insert_target == 2, "Create New PDF Tab")
                .clicked()
            {
                state.scanner_state.insert_target = 2;
            }
        });

        ui.checkbox(
            &mut state.scanner_state.run_ocr_after_insert,
            "Run OCR on scanned pages after inserting (makes text searchable & editable)",
        );

        ui.add_space(4.0);
        let can_commit = !state.scanner_state.staged_pages.is_empty();
        let btn_label = if state.scanner_state.insert_target == 2 || !has_doc {
            format!("Create Scanned PDF ({} Page(s))", staged_count)
        } else {
            format!("Insert {} Page(s) into PDF", staged_count)
        };

        let commit_btn = ui.add_enabled(
            can_commit,
            egui::Button::new(btn_label)
                .fill(if can_commit {
                    accent.linear_multiply(0.28)
                } else {
                    surface_bg
                })
                .stroke(Stroke::new(1.0, if can_commit { accent } else { border_col })),
        );
        if commit_btn.clicked() {
            commit_batch_to_pdf(state);
        }

        if let Some(info) = &state.scanner_state.status_info {
            ui.add_space(2.0);
            ui.colored_label(success_col, info);
        }
    });
}

fn poll_camera_frames(ctx: &egui::Context, state: &mut AppState) {
    let mut ended_error: Option<String> = None;
    let mut newest_frame = None;
    let mut running = false;

    if let Some(session) = state.scanner_state.session.as_ref() {
        running = session.is_running();
        newest_frame = session.take_if_newer(&mut state.scanner_state.last_frame_seq);
        if !running {
            ended_error = session.last_error();
        }
    }

    if state.scanner_state.session.is_some() && !running {
        state.scanner_state.stop_camera();
        if let Some(err) = ended_error {
            state.scanner_state.status_error = Some(err);
        }
    }

    if let Some(frame) = newest_frame {
        if let Some(img) = RgbaImage::from_raw(frame.width, frame.height, frame.rgba) {
            state.scanner_state.detect_frame_counter =
                state.scanner_state.detect_frame_counter.wrapping_add(1);

            if state
                .scanner_state
                .recent_live_frames
                .back()
                .is_some_and(|prev| prev.dimensions() != img.dimensions())
            {
                state.scanner_state.recent_live_frames.clear();
            }
            if state.scanner_state.recent_live_frames.len() >= 6 {
                state.scanner_state.recent_live_frames.pop_front();
            }
            state.scanner_state.recent_live_frames.push_back(img.clone());

            if state.scanner_state.auto_track_quad
                && !state.scanner_state.manual_quad_override
                && state.scanner_state.detect_frame_counter % 4 == 0
            {
                let oriented = if state.scanner_state.live_options.flip_horizontal {
                    flip_horizontal(&img)
                } else {
                    img.clone()
                };
                if let Some(q) = detect_document_quad(&oriented) {
                    let cur = state.scanner_state.live_options.quad;
                    state.scanner_state.live_options.quad = smooth_quad(cur, q, 0.30);
                    state.scanner_state.auto_quad_locked = true;
                } else {
                    state.scanner_state.auto_quad_locked = false;
                }
            }

            if state.scanner_state.auto_capture
                && state.scanner_state.selected_staged_idx.is_none()
            {
                let luma = downsample_luma_thumb(&img, 48, 36);
                let motion = frame_motion_score(&state.scanner_state.prev_motion_luma, &luma);
                state.scanner_state.prev_motion_luma = luma;

                let now = Instant::now();
                let in_cooldown = state
                    .scanner_state
                    .last_auto_capture
                    .is_some_and(|t| now.duration_since(t) < Duration::from_secs_f32(AUTO_CAPTURE_COOLDOWN_SECS));

                if in_cooldown || motion > STEADY_MOTION_THRESHOLD {
                    state.scanner_state.steady_since = None;
                    state.scanner_state.steady_progress = 0.0;
                } else {
                    let start = *state.scanner_state.steady_since.get_or_insert(now);
                    let elapsed = now.duration_since(start).as_secs_f32();
                    state.scanner_state.steady_progress = (elapsed / STEADY_HOLD_SECS).clamp(0.0, 1.0);
                    if elapsed >= STEADY_HOLD_SECS {
                        state.scanner_state.steady_since = None;
                        state.scanner_state.steady_progress = 0.0;
                        state.scanner_state.last_auto_capture = Some(now);
                        state.scanner_state.latest_raw_frame = Some(img);
                        capture_current_live_frame(state);
                        return;
                    }
                }
            } else {
                state.scanner_state.steady_since = None;
                state.scanner_state.steady_progress = 0.0;
            }

            state.scanner_state.latest_raw_frame = Some(img);
            if state.scanner_state.preview_enhanced_live {
                state.scanner_state.live_preview_tex = None;
            }
        }
    }

    if state.scanner_state.is_streaming() {
        ctx.request_repaint();
    }
}

fn start_camera(ctx: &egui::Context, state: &mut AppState) {
    state.scanner_state.stop_camera();
    if state.scanner_state.devices.is_empty() {
        state.scanner_state.refresh_devices();
    }
    if state.scanner_state.devices.is_empty() {
        if state.scanner_state.status_error.is_none() {
            state.scanner_state.status_error =
                Some("No webcam device found. Connect a camera or use Import Photo.".into());
        }
        return;
    }

    let dev_idx = state
        .scanner_state
        .selected_device
        .min(state.scanner_state.devices.len() - 1);
    state.scanner_state.last_frame_seq = 0;
    state.scanner_state.status_error = None;
    state.scanner_state.status_info = None;

    match WebcamSession::start(dev_idx, state.scanner_state.resolution, ctx.clone()) {
        Ok(sess) => {
            let name = state.scanner_state.devices[dev_idx].name.clone();
            state.scanner_state.session = Some(sess);
            state.scanner_state.selected_staged_idx = None;
            state.log(format!("Webcam started: {name}"));
        }
        Err(e) => {
            state.scanner_state.status_error = Some(e);
        }
    }
}

fn restart_camera(ctx: &egui::Context, state: &mut AppState) {
    start_camera(ctx, state);
}

fn capture_current_live_frame(state: &mut AppState) {
    let Some(latest) = state.scanner_state.latest_raw_frame.clone() else {
        return;
    };
    let raw = if state.scanner_state.multi_frame_denoise
        && state.scanner_state.recent_live_frames.len() >= 2
    {
        let ref_luma = downsample_luma_thumb(&latest, 48, 36);
        let steady_frames: Vec<RgbaImage> = state
            .scanner_state
            .recent_live_frames
            .iter()
            .filter(|f| {
                f.dimensions() == latest.dimensions()
                    && frame_motion_score(&ref_luma, &downsample_luma_thumb(f, 48, 36)) < 0.025
            })
            .cloned()
            .collect();
        if steady_frames.len() >= 2 {
            average_aligned_frames(&steady_frames).unwrap_or(latest)
        } else {
            latest
        }
    } else if !state.scanner_state.recent_live_frames.is_empty() {
        // Hand-held Lucky-Frame: pick the single sharpest frame from recent buffer
        state
            .scanner_state
            .recent_live_frames
            .iter()
            .max_by(|a, b| {
                frame_sharpness_score(a)
                    .partial_cmp(&frame_sharpness_score(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned()
            .unwrap_or(latest)
    } else {
        latest
    };
    let mut opts = state.scanner_state.live_options.clone();
    if !state.scanner_state.manual_quad_override || opts.quad == ScanQuad::default_full() {
        let oriented = if opts.flip_horizontal {
            flip_horizontal(&raw)
        } else {
            raw.clone()
        };
        if let Some(detected) = detect_document_quad(&oriented) {
            opts.quad = detected;
        }
    }
    let idx = state.scanner_state.next_page_id;
    state
        .scanner_state
        .capture_image(raw, opts, format!("Cam #{idx}"));
    state.scanner_state.status_info = Some(format!(
        "Captured page #{} into staging batch",
        state.scanner_state.staged_pages.len()
    ));
}

fn import_photo_dialog(state: &mut AppState) {
    if let Some(paths) = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"])
        .pick_files()
    {
        for p in paths {
            if let Ok(bytes) = std::fs::read(&p) {
                if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                    let rgba = dyn_img.to_rgba8();
                    let mut opts = state.scanner_state.live_options.clone();
                    opts.flip_horizontal = false;
                    if let Some(q) = detect_document_quad(&rgba) {
                        opts.quad = q;
                    }
                    let label = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Photo")
                        .to_string();
                    state.scanner_state.capture_image(rgba, opts, label);
                }
            }
        }
        if !state.scanner_state.staged_pages.is_empty() {
            state.scanner_state.selected_staged_idx =
                Some(state.scanner_state.staged_pages.len() - 1);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn show_viewfinder_stage(
    ui: &mut egui::Ui,
    state: &mut AppState,
    inspecting_idx: Option<usize>,
    accent: Color32,
    success_col: Color32,
    _warning_col: Color32,
    surface_bg: Color32,
    border_col: Color32,
    selection_fill: Color32,
) {
    let enhanced_preview = state.scanner_state.preview_enhanced_live;
    let show_grid = state.scanner_state.show_grid;
    let stage_w = ui.available_width().clamp(220.0, 960.0);
    let stage_h = (stage_w * 0.62).clamp(210.0, 380.0);

    // Prepare display texture
    let tex_opt: Option<egui::TextureHandle> = if let Some(idx) = inspecting_idx {
        let page = &mut state.scanner_state.staged_pages[idx];
        if enhanced_preview {
            if page.preview_dirty || page.preview_tex.is_none() {
                let rendered = render_scan_preview(&page.raw, &page.options, 1200);
                let ci = ColorImage::from_rgba_unmultiplied(
                    [rendered.width() as usize, rendered.height() as usize],
                    rendered.as_raw(),
                );
                let tex = ui.ctx().load_texture(
                    format!("scanner_staged_enh_{}", page.id),
                    ci,
                    TextureOptions::LINEAR,
                );
                page.preview_tex = Some(tex);
                page.preview_dirty = false;
            }
            page.preview_tex.clone()
        } else {
            if page.preview_dirty || page.preview_tex.is_none() {
                let oriented = if page.options.flip_horizontal {
                    flip_horizontal(&page.raw)
                } else {
                    page.raw.clone()
                };
                let ci = ColorImage::from_rgba_unmultiplied(
                    [oriented.width() as usize, oriented.height() as usize],
                    oriented.as_raw(),
                );
                let tex = ui.ctx().load_texture(
                    format!("scanner_staged_raw_{}", page.id),
                    ci,
                    TextureOptions::LINEAR,
                );
                page.preview_tex = Some(tex);
                page.preview_dirty = false;
            }
            page.preview_tex.clone()
        }
    } else if let Some(raw) = state.scanner_state.latest_raw_frame.as_ref() {
        if enhanced_preview {
            let rendered = render_scan_preview(raw, &state.scanner_state.live_options, 840);
            let ci = ColorImage::from_rgba_unmultiplied(
                [rendered.width() as usize, rendered.height() as usize],
                rendered.as_raw(),
            );
            let tex = state.scanner_state.live_preview_tex.get_or_insert_with(|| {
                ui.ctx()
                    .load_texture("scanner_live_enh", ci.clone(), TextureOptions::LINEAR)
            });
            tex.set(ci, TextureOptions::LINEAR);
            Some(tex.clone())
        } else {
            let oriented = if state.scanner_state.live_options.flip_horizontal {
                flip_horizontal(raw)
            } else {
                raw.clone()
            };
            let ci = ColorImage::from_rgba_unmultiplied(
                [oriented.width() as usize, oriented.height() as usize],
                oriented.as_raw(),
            );
            let tex = state.scanner_state.live_tex.get_or_insert_with(|| {
                ui.ctx()
                    .load_texture("scanner_live_raw", ci.clone(), TextureOptions::LINEAR)
            });
            tex.set(ci, TextureOptions::LINEAR);
            Some(tex.clone())
        }
    } else {
        None
    };

    let (stage_rect, _) = ui.allocate_exact_size(Vec2::new(stage_w, stage_h), Sense::hover());
    ui.painter().rect(
        stage_rect,
        CornerRadius::same(4),
        surface_bg,
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );

    let Some(tex) = tex_opt else {
        ui.painter().text(
            stage_rect.center() - Vec2::new(0.0, 10.0),
            egui::Align2::CENTER_CENTER,
            "Camera Preview Idle",
            egui::FontId::proportional(14.0),
            ui.visuals().text_color(),
        );
        ui.painter().text(
            stage_rect.center() + Vec2::new(0.0, 12.0),
            egui::Align2::CENTER_CENTER,
            "Click Start Camera above or Import Photo / drag an image here.",
            egui::FontId::proportional(11.5),
            ui.visuals().weak_text_color(),
        );
        return;
    };

    let tex_sz = tex.resolution_vec2();
    let pad = 8.0;
    let inner = stage_rect.shrink(pad);
    let scale = (inner.width() / tex_sz.x.max(1.0))
        .min(inner.height() / tex_sz.y.max(1.0))
        .max(0.01);
    let draw_sz = tex_sz * scale;
    let img_rect = Rect::from_center_size(inner.center(), draw_sz);

    ui.painter().image(
        tex.id(),
        img_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    if enhanced_preview {
        return;
    }

    let mut quad = active_options(state, inspecting_idx).quad.clamped();
    if inspecting_idx.is_none() && state.scanner_state.show_position_guide {
        draw_position_guide(
            ui,
            img_rect,
            tex_sz,
            quad,
            state.scanner_state.live_options.paper_size,
            state.scanner_state.guide_landscape,
            state.scanner_state.auto_quad_locked,
            success_col,
            border_col,
        );
    }

    // Draw & edit 4-corner perspective quad overlay
    let to_screen = |c: [f32; 2]| {
        Pos2::new(
            img_rect.left() + c[0] * img_rect.width(),
            img_rect.top() + c[1] * img_rect.height(),
        )
    };
    let screen_pts = [
        to_screen(quad.corners[0]),
        to_screen(quad.corners[1]),
        to_screen(quad.corners[2]),
        to_screen(quad.corners[3]),
    ];

    let quad_stroke_col = if quad.is_valid_convex() {
        accent
    } else {
        to_color32(&state.theme.active.colors.danger)
    };

    ui.painter().add(egui::Shape::convex_polygon(
        screen_pts.to_vec(),
        selection_fill.linear_multiply(0.35),
        Stroke::new(2.0, quad_stroke_col),
    ));

    if show_grid {
        let grid_col = Color32::from_rgba_unmultiplied(
            quad_stroke_col.r(),
            quad_stroke_col.g(),
            quad_stroke_col.b(),
            115,
        );
        let grid_st = Stroke::new(1.0, grid_col);
        for t in [1.0f32 / 3.0, 2.0f32 / 3.0] {
            let top = screen_pts[0].lerp(screen_pts[1], t);
            let bot = screen_pts[3].lerp(screen_pts[2], t);
            ui.painter().line_segment([top, bot], grid_st);
            let left = screen_pts[0].lerp(screen_pts[3], t);
            let right = screen_pts[1].lerp(screen_pts[2], t);
            ui.painter().line_segment([left, right], grid_st);
        }
    }

    let mut quad_changed = false;
    for (ci, &pt) in screen_pts.iter().enumerate() {
        let handle_id = ui.scope_id().with(("scanner_quad_corner", inspecting_idx, ci));
        let h_rect = Rect::from_center_size(pt, Vec2::splat(20.0));
        let resp = ui.interact(h_rect, handle_id, Sense::drag());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(pointer) = resp.interact_pointer_pos() {
                let nx = ((pointer.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.0, 1.0);
                let ny = ((pointer.y - img_rect.top()) / img_rect.height().max(1.0)).clamp(0.0, 1.0);
                quad.corners[ci] = [nx, ny];
                quad_changed = true;
            }
        }
        let r = if resp.hovered() || resp.dragged() { 7.5 } else { 6.0 };
        let fill = if resp.dragged() {
            success_col
        } else {
            Color32::WHITE
        };
        ui.painter()
            .circle(pt, r, fill, Stroke::new(2.0, quad_stroke_col));
    }

    if quad_changed {
        if inspecting_idx.is_none() {
            state.scanner_state.manual_quad_override = true;
        }
        set_active_quad(state, inspecting_idx, quad);
    }
}

fn compute_guide_norm_rect(
    img_w: f32,
    img_h: f32,
    paper: Option<PaperSize>,
    landscape: bool,
) -> [f32; 4] {
    let (pw, ph) = paper.map(|p| p.dimensions_pt()).unwrap_or((595.28, 841.89));
    let (pw, ph) = if landscape {
        (pw.max(ph) as f32, pw.min(ph) as f32)
    } else {
        (pw.min(ph) as f32, pw.max(ph) as f32)
    };
    let target_aspect = (pw / ph.max(1.0)).clamp(0.35, 2.8);
    let max_w = img_w.max(1.0) * 0.84;
    let max_h = img_h.max(1.0) * 0.86;
    let (gw, gh) = if max_w / max_h > target_aspect {
        (max_h * target_aspect, max_h)
    } else {
        (max_w, max_w / target_aspect)
    };
    let nw = (gw / img_w.max(1.0)).clamp(0.2, 0.94);
    let nh = (gh / img_h.max(1.0)).clamp(0.2, 0.94);
    let x0 = (1.0 - nw) * 0.5;
    let y0 = (1.0 - nh) * 0.5;
    [x0, y0, x0 + nw, y0 + nh]
}

fn draw_dotted_segment(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    dash_len: f32,
    gap_len: f32,
    stroke: Stroke,
) {
    let d = b - a;
    let len = d.length();
    if len < 1.0 {
        return;
    }
    let dir = d / len;
    let step = (dash_len + gap_len).max(2.0);
    let mut t = 0.0f32;
    while t < len {
        let t_end = (t + dash_len).min(len);
        painter.line_segment([a + dir * t, a + dir * t_end], stroke);
        t += step;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_position_guide(
    ui: &egui::Ui,
    img_rect: Rect,
    tex_sz: Vec2,
    quad: ScanQuad,
    paper: Option<PaperSize>,
    landscape: bool,
    auto_locked: bool,
    success_col: Color32,
    border_col: Color32,
) {
    let nr = compute_guide_norm_rect(tex_sz.x, tex_sz.y, paper, landscape);
    let guide_rect = Rect::from_min_max(
        Pos2::new(
            img_rect.left() + nr[0] * img_rect.width(),
            img_rect.top() + nr[1] * img_rect.height(),
        ),
        Pos2::new(
            img_rect.left() + nr[2] * img_rect.width(),
            img_rect.top() + nr[3] * img_rect.height(),
        ),
    );

    // Subtle dark vignette outside guide area to spotlight framing zone
    let shade = Color32::from_black_alpha(68);
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_max(img_rect.min, Pos2::new(img_rect.right(), guide_rect.top())),
        0.0,
        shade,
    );
    p.rect_filled(
        Rect::from_min_max(Pos2::new(img_rect.left(), guide_rect.bottom()), img_rect.max),
        0.0,
        shade,
    );
    p.rect_filled(
        Rect::from_min_max(
            Pos2::new(img_rect.left(), guide_rect.top()),
            Pos2::new(guide_rect.left(), guide_rect.bottom()),
        ),
        0.0,
        shade,
    );
    p.rect_filled(
        Rect::from_min_max(
            Pos2::new(guide_rect.right(), guide_rect.top()),
            Pos2::new(img_rect.right(), guide_rect.bottom()),
        ),
        0.0,
        shade,
    );

    let target_corners = [
        [nr[0], nr[1]],
        [nr[2], nr[1]],
        [nr[2], nr[3]],
        [nr[0], nr[3]],
    ];
    let avg_err: f32 = (0..4)
        .map(|i| {
            let dx = quad.corners[i][0] - target_corners[i][0];
            let dy = quad.corners[i][1] - target_corners[i][1];
            dx.hypot(dy)
        })
        .sum::<f32>()
        * 0.25;
    let aligned = auto_locked && avg_err < 0.11;

    let guide_col = if aligned {
        success_col
    } else {
        Color32::from_rgba_unmultiplied(240, 244, 250, 225)
    };
    let shadow_st = Stroke::new(2.6, Color32::from_black_alpha(115));
    let fg_st = Stroke::new(1.6, guide_col);
    let corner_st = Stroke::new(2.4, guide_col);

    let corners = [
        guide_rect.left_top(),
        guide_rect.right_top(),
        guide_rect.right_bottom(),
        guide_rect.left_bottom(),
    ];
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        draw_dotted_segment(p, a, b, 5.0, 5.0, shadow_st);
        draw_dotted_segment(p, a, b, 5.0, 5.0, fg_st);
    }

    // Crisp L-shaped corner brackets
    let blen = 16.0f32.min(guide_rect.width() * 0.22).min(guide_rect.height() * 0.22);
    let (lt, rt, rb, lb) = (corners[0], corners[1], corners[2], corners[3]);
    for seg in [
        [lt, lt + Vec2::new(blen, 0.0)],
        [lt, lt + Vec2::new(0.0, blen)],
        [rt, rt - Vec2::new(blen, 0.0)],
        [rt, rt + Vec2::new(0.0, blen)],
        [rb, rb - Vec2::new(blen, 0.0)],
        [rb, rb - Vec2::new(0.0, blen)],
        [lb, lb + Vec2::new(blen, 0.0)],
        [lb, lb - Vec2::new(0.0, blen)],
    ] {
        p.line_segment(seg, Stroke::new(3.6, Color32::from_black_alpha(120)));
        p.line_segment(seg, corner_st);
    }

    // Subtle center alignment crosshair
    let center = guide_rect.center();
    let cross_col = Color32::from_rgba_unmultiplied(guide_col.r(), guide_col.g(), guide_col.b(), 140);
    p.line_segment(
        [center - Vec2::new(7.0, 0.0), center + Vec2::new(7.0, 0.0)],
        Stroke::new(1.2, cross_col),
    );
    p.line_segment(
        [center - Vec2::new(0.0, 7.0), center + Vec2::new(0.0, 7.0)],
        Stroke::new(1.2, cross_col),
    );

    // Compact status pill at top inside viewfinder
    let msg = if aligned {
        "Aligned — press Space or Capture"
    } else {
        "Align document inside dotted guide"
    };
    let text_col = if aligned {
        success_col
    } else {
        Color32::from_rgb(240, 244, 250)
    };
    let galley = p.layout_no_wrap(msg.to_string(), egui::FontId::proportional(11.0), text_col);
    let pill_sz = galley.size() + Vec2::new(14.0, 6.0);
    let pill_pos = Pos2::new(
        guide_rect.center().x - pill_sz.x * 0.5,
        (img_rect.top() + 8.0).min(guide_rect.top() + 8.0),
    );
    let pill_rect = Rect::from_min_size(pill_pos, pill_sz);
    p.rect(
        pill_rect,
        CornerRadius::same(4),
        Color32::from_black_alpha(170),
        Stroke::new(1.0, if aligned { success_col } else { border_col }),
        egui::StrokeKind::Inside,
    );
    p.galley(pill_rect.min + Vec2::new(7.0, 3.0), galley, text_col);
}

fn ensure_staged_thumbnails(ctx: &egui::Context, state: &mut AppState) {
    for page in &mut state.scanner_state.staged_pages {
        if page.thumb_tex.is_none() || page.preview_dirty {
            let rendered = render_scan_preview(&page.raw, &page.options, 180);
            let ci = ColorImage::from_rgba_unmultiplied(
                [rendered.width() as usize, rendered.height() as usize],
                rendered.as_raw(),
            );
            let tex = ctx.load_texture(
                format!("scanner_thumb_{}", page.id),
                ci,
                TextureOptions::LINEAR,
            );
            page.thumb_tex = Some(tex);
        }
    }
}

fn run_manual_auto_detect(state: &mut AppState, inspecting_idx: Option<usize>) {
    let raw_opt = if let Some(i) = inspecting_idx {
        state.scanner_state.staged_pages.get(i).map(|p| {
            if p.options.flip_horizontal {
                flip_horizontal(&p.raw)
            } else {
                p.raw.clone()
            }
        })
    } else {
        state.scanner_state.latest_raw_frame.as_ref().map(|r| {
            if state.scanner_state.live_options.flip_horizontal {
                flip_horizontal(r)
            } else {
                r.clone()
            }
        })
    };

    if let Some(img) = raw_opt {
        if let Some(q) = detect_document_quad(&img) {
            set_active_quad(state, inspecting_idx, q);
            state.scanner_state.status_info = Some("Detected document corners".into());
        } else {
            set_active_quad(state, inspecting_idx, ScanQuad::default_inset());
            state.scanner_state.status_info =
                Some("Low contrast edges — placed inset guide; drag corners to fit".into());
        }
    }
}

fn scan_qr_from_current(state: &mut AppState, inspecting_idx: Option<usize>) {
    let raw_opt = if let Some(i) = inspecting_idx {
        state
            .scanner_state
            .staged_pages
            .get(i)
            .map(|p| (p.raw.clone(), p.options.clone(), format!("Staged Page #{}", i + 1)))
    } else {
        state
            .scanner_state
            .latest_raw_frame
            .as_ref()
            .map(|r| (r.clone(), state.scanner_state.live_options.clone(), "Webcam Frame".into()))
    };

    let Some((raw, opts, label)) = raw_opt else {
        return;
    };

    let preview = render_scan_preview(&raw, &opts, 1080);
    let dyn_img = DynamicImage::ImageRgba8(preview);
    let decoded = scan_codes_in_image(&dyn_img);
    if decoded.is_empty() {
        state.scanner_state.status_info = Some("No QR code or barcode detected in frame".into());
    } else {
        let count = decoded.len();
        state.codes_state.decoded = decoded;
        state.codes_state.source_label = label;
        state.codes_state.source_rect = None;
        state.codes_state.active_tab = 0;
        state.scanner_state.status_info =
            Some(format!("Decoded {count} code(s) — opened in QR & Barcodes"));
        state.focus_panel(PanelId::Codes);
    }
}

fn commit_batch_to_pdf(state: &mut AppState) {
    if state.scanner_state.staged_pages.is_empty() {
        return;
    }

    let mut processed_blobs: Vec<(Vec<u8>, Option<PaperSize>)> =
        Vec::with_capacity(state.scanner_state.staged_pages.len());

    for page in &state.scanner_state.staged_pages {
        match process_scan_frame(&page.raw, &page.options) {
            Ok(res) => {
                let eff_paper = effective_paper_for_image(
                    page.options.paper_size,
                    res.rgba.width(),
                    res.rgba.height(),
                );
                processed_blobs.push((res.encoded_bytes, eff_paper));
            }
            Err(e) => {
                state.scanner_state.status_error =
                    Some(format!("Failed processing page '{}': {e}", page.label));
                return;
            }
        }
    }

    let has_doc = state.handle.is_some();
    let target = if !has_doc {
        2
    } else {
        state.scanner_state.insert_target
    };
    let run_ocr = state.scanner_state.run_ocr_after_insert;

    if target == 2 {
        let inputs: Vec<MergeInput<'_>> = processed_blobs
            .iter()
            .map(|(bytes, paper)| MergeInput::ImageBytes {
                bytes: bytes.clone(),
                paper: *paper,
            })
            .collect();

        match merge_pdfs(&inputs) {
            Ok(mut merged) => {
                if let Ok(bytes) = save_document_to_bytes(&mut merged) {
                    if let Ok(h) = PdfDocumentHandle::from_bytes(bytes, None) {
                        state.new_empty_tab();
                        state.project = None;
                        let count = inputs.len();
                        state.install_handle(h, format!("Created scanned PDF ({count} page(s))"));
                        let tid = state.tabs[state.active_tab_idx].id;
                        state.tabs[state.active_tab_idx].title = format!("Scanned-{tid}.pdf");
                        state.scanner_state.staged_pages.clear();
                        state.scanner_state.selected_staged_idx = None;
                        state.scanner_state.status_info =
                            Some(format!("Created Scanned-{tid}.pdf ({count} page(s))"));
                        if run_ocr {
                            let pages: Vec<usize> = (0..count).collect();
                            state.start_ocr_scan(pages, None);
                        }
                    }
                }
            }
            Err(e) => {
                state.scanner_state.status_error = Some(format!("Create PDF failed: {e}"));
            }
        }
        return;
    }

    let total_pages = state
        .handle
        .as_ref()
        .map(|h| h.pages.len())
        .unwrap_or(0);
    let mut insert_at = if target == 0 {
        total_pages
    } else {
        (state.active_page + 1).min(total_pages)
    };

    let before = state.snapshot_before_mutation();
    let mut created_indices = Vec::with_capacity(processed_blobs.len());
    let mut err_msg: Option<String> = None;

    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
        for (bytes, paper) in processed_blobs {
            match insert_images_as_pages(doc, &[bytes], insert_at, paper) {
                Ok(idxs) => {
                    created_indices.extend(idxs);
                    insert_at += 1;
                }
                Err(e) => {
                    err_msg = Some(format!("Insert scan page failed: {e}"));
                    break;
                }
            }
        }
    }

    if let Some(e) = err_msg {
        state.scanner_state.status_error = Some(e);
        return;
    }

    let count = created_indices.len();
    state.commit_mutation(&format!("Inserted {count} webcam scanned page(s)"), before);
    if let Some(&first) = created_indices.first() {
        state.active_page = first;
    }
    state.scanner_state.staged_pages.clear();
    state.scanner_state.selected_staged_idx = None;
    state.scanner_state.status_info = Some(format!("Inserted {count} page(s) into PDF"));

    if run_ocr && !created_indices.is_empty() {
        state.start_ocr_scan(created_indices, None);
    }
}

fn active_options(state: &AppState, inspecting_idx: Option<usize>) -> &ScanProcessOptions {
    if let Some(i) = inspecting_idx {
        &state.scanner_state.staged_pages[i].options
    } else {
        &state.scanner_state.live_options
    }
}

fn active_options_mut(state: &mut AppState, inspecting_idx: Option<usize>) -> &mut ScanProcessOptions {
    if let Some(i) = inspecting_idx {
        &mut state.scanner_state.staged_pages[i].options
    } else {
        &mut state.scanner_state.live_options
    }
}

fn set_active_quad(state: &mut AppState, inspecting_idx: Option<usize>, quad: ScanQuad) {
    active_options_mut(state, inspecting_idx).quad = quad.clamped();
    mark_active_dirty(state, inspecting_idx);
}

fn mark_active_dirty(state: &mut AppState, inspecting_idx: Option<usize>) {
    if let Some(i) = inspecting_idx {
        if let Some(p) = state.scanner_state.staged_pages.get_mut(i) {
            p.preview_dirty = true;
        }
    } else {
        state.scanner_state.live_preview_tex = None;
    }
}

fn paper_label(paper: Option<PaperSize>) -> &'static str {
    match paper {
        Some(PaperSize::A4) => "A4 (Fit)",
        Some(PaperSize::Letter) => "Letter (Fit)",
        Some(PaperSize::Legal) => "Legal (Fit)",
        Some(PaperSize::A5) => "A5 (Fit)",
        _ => "Auto (Crop Aspect)",
    }
}
