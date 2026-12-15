use crate::branding::show_full_logo;
use crate::canvas::copy_text_to_clipboard;
use crate::state::{detect_monitor_physical_ppi, AppState, RulerUnit};
use eframe::egui;
use pede_ef_plugin_api::ThemeSpec;

pub fn show_console_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let stats = state.render_cache.stats();
    let mmap_mb = state
        .handle
        .as_ref()
        .map(|h| h.file_size() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);

    ui.horizontal_wrapped(|ui| {
        ui.monospace(format!(
            "File: {:.2} MB | TileCache: {:.1}/{:.0} MB ({}) | ThumbCache: {:.1}/{:.0} MB ({})",
            mmap_mb,
            stats.tile_bytes as f64 / (1024.0 * 1024.0),
            stats.tile_budget_bytes as f64 / (1024.0 * 1024.0),
            stats.tile_entries,
            stats.thumb_bytes as f64 / (1024.0 * 1024.0),
            stats.thumb_budget_bytes as f64 / (1024.0 * 1024.0),
            stats.thumb_entries,
        ));
        if ui.small_button("Copy MCP Config").clicked() {
            let exe = std::env::current_exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "pede-ef.exe".into());
            let snippet = serde_json::json!({
                "mcpServers": {
                    "pede-ef": {
                        "command": exe,
                        "args": ["--mcp"]
                    }
                }
            })
            .to_string();
            copy_text_to_clipboard(state, &snippet, "MCP JSON config");
        }
        if ui.small_button("Open MCP Guide").clicked() {
            state.focus_panel(pede_ef_plugin_api::PanelId::Mcp);
        }
    });
    ui.separator();
    egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
        for line in &state.logs {
            ui.monospace(line);
        }
    });
}

pub fn show_settings_panel(ui: &mut egui::Ui, state: &mut AppState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.strong("Theme (JSON)");
        let cur_name = state.theme.active.name.clone();
        let themes: Vec<(String, std::path::PathBuf)> = state
            .theme
            .available_themes
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("theme_selector")
                .selected_text(&cur_name)
                .show_ui(ui, |ui| {
                    for (label, path) in &themes {
                        if ui.selectable_label(cur_name == *label, label).clicked() {
                            if let Ok(loaded) = ThemeSpec::load_from_file(path) {
                                state.theme.active = loaded;
                                state.theme.active_path = Some(path.clone());
                            } else if label.contains("Dark") {
                                state.theme.active = ThemeSpec::default_dark();
                                state.theme.active_path = None;
                            } else if label.contains("Light") {
                                state.theme.active = ThemeSpec::default_light();
                                state.theme.active_path = None;
                            }
                        }
                    }
                });
            if ui.button("Dark").clicked() {
                state.theme.active = ThemeSpec::default_dark();
            }
            if ui.button("Light").clicked() {
                state.theme.active = ThemeSpec::default_light();
            }
            if ui.button("Load JSON...").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                    if let Ok(t) = ThemeSpec::load_from_file(&p) {
                        state.theme.active = t;
                        state.theme.active_path = Some(p);
                    }
                }
            }
            if ui.button("Export Theme JSON...").clicked() {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_file_name("custom_theme.json")
                    .save_file()
                {
                    let _ = state.theme.active.save_to_file(&p);
                }
            }
        });

        ui.separator();
        ui.strong("Typography & Font Customization");
        egui::Grid::new("font_prefs").num_columns(2).show(ui, |ui| {
            ui.label("UI Font Family:");
            egui::ComboBox::from_id_salt("ui_font_combo")
                .selected_text(&state.theme.active.typography.ui_font_family)
                .show_ui(ui, |ui| {
                    for fam in state.theme.system_font_families.iter().take(120) {
                        ui.selectable_value(
                            &mut state.theme.active.typography.ui_font_family,
                            fam.clone(),
                            fam,
                        );
                    }
                });
            ui.end_row();

            ui.label("Mono Font Family:");
            egui::ComboBox::from_id_salt("mono_font_combo")
                .selected_text(&state.theme.active.typography.mono_font_family)
                .show_ui(ui, |ui| {
                    for fam in state.theme.system_font_families.iter().take(120) {
                        ui.selectable_value(
                            &mut state.theme.active.typography.mono_font_family,
                            fam.clone(),
                            fam,
                        );
                    }
                });
            ui.end_row();

            ui.label("UI Font Size:");
            ui.add(egui::Slider::new(&mut state.theme.active.typography.ui_font_size, 9.0..=24.0));
            ui.end_row();

            ui.label("Mono Font Size:");
            ui.add(egui::Slider::new(&mut state.theme.active.typography.mono_font_size, 9.0..=22.0));
            ui.end_row();

            ui.label("Custom TTF/OTF:");
            ui.horizontal(|ui| {
                if ui.small_button("Browse Font...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Fonts", &["ttf", "otf"])
                        .pick_file()
                    {
                        state.theme.active.typography.custom_font_path =
                            Some(p.to_string_lossy().into_owned());
                    }
                }
                if state.theme.active.typography.custom_font_path.is_some()
                    && ui.small_button("Reset").clicked()
                {
                    state.theme.active.typography.custom_font_path = None;
                }
            });
            ui.end_row();
        });

        ui.separator();
        ui.strong("Zoom & Memory Budget");
        egui::Grid::new("zoom_prefs").num_columns(2).show(ui, |ui| {
            ui.label("Zoom Step Factor:");
            ui.add(egui::Slider::new(&mut state.theme.active.zoom.step_factor, 1.02..=1.5));
            ui.end_row();
            ui.label("Min Zoom:");
            ui.add(egui::Slider::new(&mut state.theme.active.zoom.min_zoom, 0.05..=0.5));
            ui.end_row();
            ui.label("Max Zoom:");
            ui.add(egui::Slider::new(&mut state.theme.active.zoom.max_zoom, 2.0..=24.0));
            ui.end_row();
            ui.label("Render Cache (MB):");
            if ui
                .add(egui::Slider::new(&mut state.cache_budget_mb, 32..=2048))
                .changed()
            {
                state.render_cache.set_tile_budget_mb(state.cache_budget_mb);
            }
            ui.end_row();
        });

        ui.separator();
        ui.strong("Rulers & 1:1 Real-Life Physical Scale");
        show_ruler_calibration_widget(ui, state);

        ui.separator();
        ui.strong(format!("Loaded Mods ({})", state.mods.len()));
        if state.mods.is_empty() {
            ui.small("No mods in ./mods/. See mods/README.md to add themes or external tool hooks.");
        } else {
            for m in &state.mods {
                ui.small(format!("{} v{} — {}", m.manifest.name, m.manifest.version, m.manifest.description));
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            show_full_logo(ui, &state.theme.active, 32.0)
                .on_hover_text("pede-ef - pdf editor");
            ui.add_space(4.0);
            ui.small(concat!(
                "pede-ef - pdf editor · High-Performance Rust PDF Studio · v",
                env!("CARGO_PKG_VERSION")
            ));
        });
        ui.add_space(6.0);
    });
}

pub fn show_ruler_calibration_widget(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = crate::theme::to_color32(&state.theme.active.colors.accent);
    let ppp = ui.ctx().pixels_per_point().max(0.25);

    ui.horizontal_wrapped(|ui| {
        if ui.checkbox(&mut state.show_rulers, "Show 4-Edge Rulers").changed() {
            state.save_display_prefs();
        }
        ui.label("Unit:");
        egui::ComboBox::from_id_salt("settings_ruler_unit_combo")
            .selected_text(state.ruler_unit.label())
            .width(64.0)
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
    });

    ui.horizontal_wrapped(|ui| {
        ui.label("Screen PPI:");
        if ui
            .add(
                egui::DragValue::new(&mut state.monitor_physical_ppi)
                    .speed(0.5)
                    .range(48.0..=500.0)
                    .suffix(" PPI"),
            )
            .changed()
        {
            state.save_display_prefs();
        }
        if ui.small_button("Auto-Detect").clicked() {
            state.monitor_ppi_detected = detect_monitor_physical_ppi();
            if let Some(d) = state.monitor_ppi_detected {
                state.monitor_physical_ppi = d;
                state.save_display_prefs();
                state.log(format!("Detected monitor physical density: {d:.1} PPI"));
            } else {
                state.log("OS EDID physical size unavailable; calibrate using a physical ruler below.");
            }
        }
        if let Some(d) = state.monitor_ppi_detected {
            ui.small(format!("(OS: {d:.1} PPI · OS Scale: {:.0}%)", ppp * 100.0));
        }
        if ui.button("Apply 1:1 Real Size Zoom").clicked() {
            let rz = state.real_size_zoom(ppp);
            state.zoom = rz;
            state.last_zoom_change_time = Some(std::time::Instant::now());
            state.log(format!("Set 1:1 physical real-size zoom ({:.1}%)", rz * 100.0));
        }
    });

    // Visual ruler calibration strip: 50 mm reference bar rendered at current `monitor_physical_ppi`
    let ref_mm = 50.0_f32;
    let bar_logical_px = (ref_mm / 25.4) * state.monitor_physical_ppi / ppp;
    ui.small("Hold a physical mm/cm ruler against the bar below and adjust Screen PPI until it measures 50 mm (5.0 cm):");
    let desired_w = bar_logical_px.clamp(40.0, ui.available_width().max(80.0));
    let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(desired_w, 22.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(bar_rect, 2.0, accent.linear_multiply(0.18));
    painter.rect_stroke(bar_rect, 2.0, egui::Stroke::new(1.5, accent), egui::StrokeKind::Inside);
    for i in 0..=50 {
        let frac = (i as f32) / 50.0;
        let x = bar_rect.left() + bar_rect.width() * frac;
        let tick_h = if i % 10 == 0 {
            13.0
        } else if i % 5 == 0 {
            9.0
        } else {
            5.0
        };
        painter.line_segment(
            [
                egui::pos2(x, bar_rect.bottom()),
                egui::pos2(x, bar_rect.bottom() - tick_h),
            ],
            egui::Stroke::new(1.0, accent),
        );
    }
    painter.text(
        bar_rect.center_top() + egui::vec2(0.0, 2.0),
        egui::Align2::CENTER_TOP,
        "5.0 cm / 50 mm",
        egui::FontId::monospace(10.0),
        ui.visuals().text_color(),
    );

    ui.separator();
    ui.strong("Startup & Help");
    if ui
        .checkbox(
            &mut state.show_guide_on_startup,
            "Show User Guide & Examples on startup",
        )
        .on_hover_text("Automatically open the quick-start guide and command reference whenever pede-ef starts")
        .changed()
    {
        state.save_display_prefs();
    }
    ui.horizontal(|ui| {
        if ui
            .button("Show User Guide")
            .on_hover_text("Open the interactive User Guide, workflows, and examples")
            .clicked()
        {
            state.show_guide_modal = true;
        }
        if ui
            .button("About pede-ef")
            .on_hover_text("View version, architecture overview, and portable workspace path")
            .clicked()
        {
            state.show_about_modal = true;
        }
    });
}
