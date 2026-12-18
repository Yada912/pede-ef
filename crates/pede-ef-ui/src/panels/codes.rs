use crate::canvas::copy_text_to_clipboard;
use crate::icons::{icon_button, small_icon_button, IconKind};
use crate::state::{fit_image_placement, ActiveTool, AppState};
use crate::theme::to_color32;
use crate::widgets::{panel_empty_state, panel_section_card, panel_toolbar_bar};
use eframe::egui;
use pede_ef_core::ops::codes::{
    build_email_payload, build_geo_payload, build_sms_payload, build_vcard_payload,
    build_wifi_payload, generate_code_image, scan_codes_in_image, CodeGenFormat, QrErrorCorrection,
};
use pede_ef_core::ops::images::add_image_to_page;
use pede_ef_core::ops::links::{add_link, LinkTarget};
use pede_ef_core::ops::text::{add_text_box, TextAlign, TextBoxSpec};

pub fn show_codes_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let has_doc = state.handle.is_some();

    panel_toolbar_bar(ui, |ui| {
        ui.selectable_value(&mut state.codes_state.active_tab, 0, "Scan & Decode");
        ui.selectable_value(&mut state.codes_state.active_tab, 1, "Generate & Insert");
        ui.separator();
        let box_scan_on = state.active_tool == ActiveTool::BoxCodeScan;
        if ui
            .add_enabled(
                has_doc,
                egui::Button::new(if box_scan_on {
                    "Drawing Scan Box..."
                } else {
                    "Box Scan Region"
                })
                .selected(box_scan_on),
            )
            .on_hover_text("Drag a box over any QR code or barcode on the page to scan it")
            .clicked()
        {
            state.active_tool = if box_scan_on {
                ActiveTool::Select
            } else {
                ActiveTool::BoxCodeScan
            };
        }
    });

    if state.codes_state.active_tab == 0 {
        show_scan_decode_tab(ui, state, accent, has_doc);
    } else {
        show_generate_tab(ui, state, accent, has_doc);
    }
}

fn show_scan_decode_tab(
    ui: &mut egui::Ui,
    state: &mut AppState,
    accent: egui::Color32,
    has_doc: bool,
) {
    panel_section_card(ui, "Scan Controls", |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(has_doc, egui::Button::new("Scan Selected Object"))
                .on_hover_text("Decode QR / barcode inside currently selected image or region")
                .clicked()
            {
                crate::app::trigger_qr_scan_selection(state);
            }
            if ui
                .add_enabled(has_doc, egui::Button::new("Scan Full Active Page"))
                .on_hover_text("Render active page at high DPI and scan all visible codes")
                .clicked()
            {
                if let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) {
                    let page = state.active_page;
                    let (pw, ph) = state
                        .rendered_page_dimensions
                        .get(&page)
                        .copied()
                        .unwrap_or((612.0, 792.0));
                    match state
                        .renderer
                        .render_region_image(&bytes, page, [0.0, 0.0, pw, ph], 240)
                    {
                        Ok(img) => {
                            let decoded = scan_codes_in_image(&img);
                            state.codes_state.decoded = decoded;
                            state.codes_state.source_label = format!("Full Page {}", page + 1);
                            state.codes_state.source_rect = Some([72.0, ph - 220.0, 220.0, ph - 72.0]);
                            state.log(format!(
                                "Page {} code scan found {} code(s)",
                                page + 1,
                                state.codes_state.decoded.len()
                            ));
                        }
                        Err(e) => state.log(format!("Page code scan failed: {e}")),
                    }
                }
            }
            if !state.codes_state.source_label.is_empty() {
                ui.small(format!("Source: {}", state.codes_state.source_label));
            }
        });
    });

    if state.codes_state.decoded.is_empty() {
        panel_empty_state(
            ui,
            "No QR codes or barcodes decoded yet",
            "Supports QR, Aztec, Data Matrix, PDF417, EAN-8/13, UPC-A/E, Code 39/93/128, ITF & Codabar. Click Box Scan Region or select an image.",
        );
        return;
    }

    let results = state.codes_state.decoded.clone();
    let source_rect = state.codes_state.source_rect;
    for (idx, code) in results.iter().enumerate() {
        panel_section_card(
            ui,
            &format!("#{} {} · {}", idx + 1, code.format, code.kind.label()),
            |ui| {
                let mut text_ro = code.text.clone();
                ui.add(
                    egui::TextEdit::multiline(&mut text_ro)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal_wrapped(|ui| {
                    if small_icon_button(ui, IconKind::Copy, "Copy", false, accent, "Copy decoded payload")
                        .clicked()
                    {
                        copy_text_to_clipboard(state, &code.text, "decoded barcode payload");
                        state.add_external_text_to_clipboard(code.text.clone());
                    }
                    if ui
                        .button("Edit in Generator")
                        .on_hover_text("Load this payload and format into Generate & Insert tab")
                        .clicked()
                    {
                        state.codes_state.gen_opts.payload = code.text.clone();
                        state.codes_state.payload_preset = 0;
                        state.codes_state.preview_dirty = true;
                        state.codes_state.active_tab = 1;
                    }
                    if let Some(uri) = &code.link {
                        if ui.button("Open Link").clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(uri.clone()));
                        }
                        if has_doc && let Some(r) = source_rect {
                            if ui.button("Embed Link").clicked() {
                                let before = state.snapshot_before_mutation();
                                let page = state.active_page;
                                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                                    if add_link(doc, page, r, LinkTarget::Uri(uri.clone())).is_ok() {
                                        state.commit_mutation("Embedded scanned code link", before);
                                    }
                                }
                            }
                        }
                    }
                    if has_doc && ui.button("Insert as Text").clicked() {
                        let before = state.snapshot_before_mutation();
                        let page = state.active_page;
                        let (tx, ty) = source_rect
                            .map(|r| (r[0], (r[1] - 24.0).max(20.0)))
                            .unwrap_or((96.0, 120.0));
                        let spec = TextBoxSpec {
                            x_pt: tx,
                            y_pt: ty,
                            width_pt: 220.0,
                            height_pt: 28.0,
                            text: code.text.clone(),
                            font_name: state.textbox_font.clone(),
                            font_size: 10.0,
                            color_rgb: [0, 0, 0],
                            bg_color_rgb: None,
                            border_color_rgb: None,
                            rotation_deg: 0.0,
                            align: TextAlign::Left,
                        };
                        if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                            if add_text_box(doc, page, &spec).is_ok() {
                                state.commit_mutation("Inserted code payload text box", before);
                            }
                        }
                    }
                });
            },
        );
    }
}

fn show_generate_tab(
    ui: &mut egui::Ui,
    state: &mut AppState,
    accent: egui::Color32,
    has_doc: bool,
) {
    panel_section_card(ui, "Code Type & Content Template", |ui| {
        let mut dirty = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Format:");
            let cur_fmt = state.codes_state.gen_opts.format;
            egui::ComboBox::from_id_salt("code_gen_format_combo")
                .selected_text(cur_fmt.label())
                .width(190.0)
                .show_ui(ui, |ui| {
                    for &fmt in CodeGenFormat::all() {
                        if ui
                            .selectable_value(&mut state.codes_state.gen_opts.format, fmt, fmt.label())
                            .clicked()
                        {
                            if state.codes_state.gen_opts.payload.trim().is_empty()
                                || state.codes_state.payload_preset == 0
                            {
                                state.codes_state.gen_opts.payload = fmt.sample_payload().into();
                            }
                            if fmt.is_2d() {
                                state.codes_state.gen_opts.width_px = 280;
                                state.codes_state.gen_opts.height_px = 280;
                            } else {
                                state.codes_state.gen_opts.width_px = 340;
                                state.codes_state.gen_opts.height_px = 120;
                            }
                            dirty = true;
                        }
                    }
                });

            if ui.small_button("Sample").clicked() {
                state.codes_state.gen_opts.payload =
                    state.codes_state.gen_opts.format.sample_payload().into();
                state.codes_state.payload_preset = 0;
                dirty = true;
            }
        });

        ui.horizontal_wrapped(|ui| {
            for (idx, lbl) in [
                (0, "Plain / URL"),
                (1, "Wi-Fi"),
                (2, "vCard Contact"),
                (3, "Email"),
                (4, "SMS"),
                (5, "Geo"),
            ] {
                if ui
                    .selectable_label(state.codes_state.payload_preset == idx, lbl)
                    .clicked()
                {
                    state.codes_state.payload_preset = idx;
                    dirty = true;
                }
            }
        });

        match state.codes_state.payload_preset {
            1 => {
                egui::Grid::new("qr_wifi_grid").num_columns(2).show(ui, |ui| {
                    ui.label("SSID:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.wifi_ssid).changed();
                    ui.end_row();
                    ui.label("Password:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.wifi_pass).changed();
                    ui.end_row();
                    ui.label("Security:");
                    ui.horizontal(|ui| {
                        for auth in ["WPA", "WEP", "nopass"] {
                            dirty |= ui
                                .selectable_value(&mut state.codes_state.wifi_auth, auth.into(), auth)
                                .changed();
                        }
                        dirty |= ui.checkbox(&mut state.codes_state.wifi_hidden, "Hidden").changed();
                    });
                    ui.end_row();
                });
                if dirty {
                    state.codes_state.gen_opts.payload = build_wifi_payload(
                        &state.codes_state.wifi_ssid,
                        &state.codes_state.wifi_pass,
                        &state.codes_state.wifi_auth,
                        state.codes_state.wifi_hidden,
                    );
                }
            }
            2 => {
                egui::Grid::new("qr_vcard_grid").num_columns(2).show(ui, |ui| {
                    ui.label("Name:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.vcard_name).changed();
                    ui.end_row();
                    ui.label("Org:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.vcard_org).changed();
                    ui.end_row();
                    ui.label("Phone:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.vcard_phone).changed();
                    ui.end_row();
                    ui.label("Email:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.vcard_email).changed();
                    ui.end_row();
                    ui.label("URL:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.vcard_url).changed();
                    ui.end_row();
                });
                if dirty {
                    state.codes_state.gen_opts.payload = build_vcard_payload(
                        &state.codes_state.vcard_name,
                        &state.codes_state.vcard_org,
                        &state.codes_state.vcard_phone,
                        &state.codes_state.vcard_email,
                        &state.codes_state.vcard_url,
                    );
                }
            }
            3 => {
                egui::Grid::new("qr_email_grid").num_columns(2).show(ui, |ui| {
                    ui.label("To:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.email_to).changed();
                    ui.end_row();
                    ui.label("Subject:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.email_subject).changed();
                    ui.end_row();
                    ui.label("Body:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.email_body).changed();
                    ui.end_row();
                });
                if dirty {
                    state.codes_state.gen_opts.payload = build_email_payload(
                        &state.codes_state.email_to,
                        &state.codes_state.email_subject,
                        &state.codes_state.email_body,
                    );
                }
            }
            4 => {
                egui::Grid::new("qr_sms_grid").num_columns(2).show(ui, |ui| {
                    ui.label("Phone:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.sms_phone).changed();
                    ui.end_row();
                    ui.label("Message:");
                    dirty |= ui.text_edit_singleline(&mut state.codes_state.sms_msg).changed();
                    ui.end_row();
                });
                if dirty {
                    state.codes_state.gen_opts.payload =
                        build_sms_payload(&state.codes_state.sms_phone, &state.codes_state.sms_msg);
                }
            }
            5 => {
                egui::Grid::new("qr_geo_grid").num_columns(2).show(ui, |ui| {
                    ui.label("Lat / Lon:");
                    ui.horizontal(|ui| {
                        dirty |= ui.add(egui::TextEdit::singleline(&mut state.codes_state.geo_lat).desired_width(90.0)).changed();
                        dirty |= ui.add(egui::TextEdit::singleline(&mut state.codes_state.geo_lon).desired_width(90.0)).changed();
                    });
                    ui.end_row();
                });
                if dirty {
                    state.codes_state.gen_opts.payload =
                        build_geo_payload(&state.codes_state.geo_lat, &state.codes_state.geo_lon);
                }
            }
            _ => {}
        }

        ui.small("Encoded Message / Payload:");
        if ui
            .add(
                egui::TextEdit::multiline(&mut state.codes_state.gen_opts.payload)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            dirty = true;
        }

        ui.horizontal_wrapped(|ui| {
            ui.small("EC:");
            for ec in [
                QrErrorCorrection::L,
                QrErrorCorrection::M,
                QrErrorCorrection::Q,
                QrErrorCorrection::H,
            ] {
                dirty |= ui
                    .selectable_value(
                        &mut state.codes_state.gen_opts.error_correction,
                        ec,
                        ec.as_str(),
                    )
                    .changed();
            }
            ui.separator();
            dirty |= ui
                .add(
                    egui::DragValue::new(&mut state.codes_state.gen_opts.width_px)
                        .range(64..=1024)
                        .prefix("W "),
                )
                .changed();
            dirty |= ui
                .add(
                    egui::DragValue::new(&mut state.codes_state.gen_opts.height_px)
                        .range(48..=1024)
                        .prefix("H "),
                )
                .changed();
            dirty |= ui
                .add(
                    egui::DragValue::new(&mut state.codes_state.gen_opts.margin)
                        .range(0..=16)
                        .prefix("Margin "),
                )
                .changed();
        });

        ui.horizontal_wrapped(|ui| {
            let mut fg = egui::Color32::from_rgba_unmultiplied(
                state.codes_state.gen_opts.fg_rgba[0],
                state.codes_state.gen_opts.fg_rgba[1],
                state.codes_state.gen_opts.fg_rgba[2],
                255,
            );
            ui.small("Fg:");
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut fg,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                state.codes_state.gen_opts.fg_rgba = [fg.r(), fg.g(), fg.b(), 255];
                dirty = true;
            }
            let mut bg = egui::Color32::from_rgba_unmultiplied(
                state.codes_state.gen_opts.bg_rgba[0],
                state.codes_state.gen_opts.bg_rgba[1],
                state.codes_state.gen_opts.bg_rgba[2],
                255,
            );
            ui.small("Bg:");
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut bg,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                state.codes_state.gen_opts.bg_rgba = [bg.r(), bg.g(), bg.b(), 255];
                dirty = true;
            }
            dirty |= ui
                .checkbox(&mut state.codes_state.gen_opts.transparent_bg, "Transparent Bg")
                .changed();
        });

        if dirty {
            state.codes_state.preview_dirty = true;
        }
    });

    if state.codes_state.preview_dirty {
        state.codes_state.preview_dirty = false;
        match generate_code_image(&state.codes_state.gen_opts) {
            Ok(gen_res) => {
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [gen_res.width as usize, gen_res.height as usize],
                    &gen_res.rgba,
                );
                state.codes_state.preview_tex = Some(ui.ctx().load_texture(
                    "pede_ef_code_gen_preview",
                    ci,
                    egui::TextureOptions::NEAREST,
                ));
                state.codes_state.preview_png = gen_res.png_bytes;
                state.codes_state.preview_svg = gen_res.svg;
                state.codes_state.gen_error = None;
            }
            Err(e) => {
                state.codes_state.gen_error = Some(e);
            }
        }
    }

    panel_section_card(ui, "Preview & Insert onto Page", |ui| {
        if let Some(err) = &state.codes_state.gen_error {
            ui.colored_label(ui.visuals().error_fg_color, err);
        } else if let Some(tex) = &state.codes_state.preview_tex {
            let sz = tex.resolution_vec2().max(egui::vec2(1.0, 1.0));
            let max_w = ui.available_width().clamp(120.0, 260.0);
            let scale = (max_w / sz.x).min(200.0 / sz.y).min(1.5);
            let disp = sz * scale;
            ui.vertical_centered(|ui| {
                egui::Frame::NONE
                    .fill(egui::Color32::from_gray(236))
                    .corner_radius(4.0)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.image(egui::load::SizedTexture::new(tex.id(), disp));
                    });
            });
        }

        ui.horizontal_wrapped(|ui| {
            let png_ready = !state.codes_state.preview_png.is_empty();
            if ui
                .add_enabled(has_doc && png_ready, egui::Button::new("Add to Active Page"))
                .on_hover_text("Insert generated code image onto the current PDF page")
                .clicked()
            {
                let png = state.codes_state.preview_png.clone();
                let before = state.snapshot_before_mutation();
                let page = state.active_page;
                let (pw, ph) = state
                    .rendered_page_dimensions
                    .get(&page)
                    .copied()
                    .unwrap_or((612.0, 792.0));
                let placement = fit_image_placement(&png, pw * 0.5, ph * 0.5, 130.0, true);
                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                    match add_image_to_page(doc, page, &png, placement) {
                        Ok(n) => {
                            state.commit_mutation(format!("Inserted code image {n}"), before);
                        }
                        Err(e) => state.log(format!("Insert code failed: {e}")),
                    }
                }
            }
            if small_icon_button(ui, IconKind::Copy, "SVG", false, accent, "Copy vector SVG")
                .clicked()
                && !state.codes_state.preview_svg.is_empty()
            {
                let svg = state.codes_state.preview_svg.clone();
                copy_text_to_clipboard(state, &svg, "code SVG");
            }
            if ui.small_button("Save PNG...").clicked() && png_ready {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_file_name("barcode.png")
                    .save_file()
                {
                    let _ = std::fs::write(&path, &state.codes_state.preview_png);
                    state.log(format!("Saved {}", path.display()));
                }
            }
            if ui.small_button("Save SVG...").clicked() && !state.codes_state.preview_svg.is_empty()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("SVG", &["svg"])
                    .set_file_name("barcode.svg")
                    .save_file()
                {
                    let _ = std::fs::write(&path, &state.codes_state.preview_svg);
                    state.log(format!("Saved {}", path.display()));
                }
            }
        });
    });

    let _ = icon_button;
}
