use crate::branding::show_full_logo;
use crate::canvas::copy_text_to_clipboard;
use crate::state::AppState;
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
            ui.small("pede-ef - pdf editor · High-Performance Rust PDF Studio · v0.2.0");
        });
        ui.add_space(6.0);
    });
}
