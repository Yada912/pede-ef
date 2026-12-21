use crate::branding::show_full_logo;
use crate::canvas::copy_text_to_clipboard;
use crate::icons::{danger_icon_button, small_icon_button, IconKind};
use crate::state::{detect_monitor_physical_ppi, AppState, RulerUnit};
use crate::theme::{optional_color32, to_color32};
use crate::widgets::panel_section_card;
use eframe::egui;
use pede_ef_plugin_api::{BackgroundFit, PanelId, ThemeSpec};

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
            state.focus_panel(PanelId::Mcp);
        }
    });
    ui.separator();
    egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
        for line in &state.logs {
            ui.monospace(line);
        }
    });
}

fn edit_hex_color(ui: &mut egui::Ui, label: &str, hex: &mut String, fallback: &str) {
    ui.label(label);
    let fb = to_color32(fallback);
    let mut c32 = optional_color32(hex, fb);
    let mut rgba = [c32.r(), c32.g(), c32.b(), c32.a()];
    ui.horizontal(|ui| {
        if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
            c32 = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
            if c32.a() == 255 {
                *hex = format!("#{:02X}{:02X}{:02X}", c32.r(), c32.g(), c32.b());
            } else {
                *hex = format!("#{:02X}{:02X}{:02X}{:02X}", c32.r(), c32.g(), c32.b(), c32.a());
            }
        }
        ui.add(egui::TextEdit::singleline(hex).desired_width(82.0));
    });
    ui.end_row();
}

pub fn show_settings_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);

    panel_section_card(ui, "Theme Presets (JSON)", |ui| {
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
                                state.theme.clear_bg_texture_cache();
                            } else if label.contains("Dark") {
                                state.theme.active = ThemeSpec::default_dark();
                                state.theme.active_path = None;
                                state.theme.clear_bg_texture_cache();
                            } else if label.contains("Light") {
                                state.theme.active = ThemeSpec::default_light();
                                state.theme.active_path = None;
                                state.theme.clear_bg_texture_cache();
                            }
                        }
                    }
                });
            if ui.button("Dark").clicked() {
                state.theme.active = ThemeSpec::default_dark();
                state.theme.clear_bg_texture_cache();
            }
            if ui.button("Light").clicked() {
                state.theme.active = ThemeSpec::default_light();
                state.theme.clear_bg_texture_cache();
            }
            if ui.button("Load JSON...").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                    if let Ok(t) = ThemeSpec::load_from_file(&p) {
                        state.theme.active = t;
                        state.theme.active_path = Some(p);
                        state.theme.clear_bg_texture_cache();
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
                    state.log(format!("Saved theme to {}", p.display()));
                }
            }
        });
    });

    panel_section_card(ui, "Transparency & Glass Opacity", |ui| {
        egui::Grid::new("opacity_prefs_grid").num_columns(2).show(ui, |ui| {
            ui.label("Panel Background Alpha:");
            ui.add(egui::Slider::new(&mut state.theme.active.opacity.panel_bg_alpha, 0.25..=1.0));
            ui.end_row();
            ui.label("Section Card Surface Alpha:");
            ui.add(egui::Slider::new(&mut state.theme.active.opacity.surface_alpha, 0.25..=1.0));
            ui.end_row();
            ui.label("Menu / Toolbar Alpha:");
            ui.add(egui::Slider::new(&mut state.theme.active.opacity.toolbar_alpha, 0.25..=1.0));
            ui.end_row();
            ui.label("Modal / Window Alpha:");
            ui.add(egui::Slider::new(&mut state.theme.active.opacity.window_alpha, 0.25..=1.0));
            ui.end_row();
            ui.label("Dock Tab Bar Alpha:");
            ui.add(egui::Slider::new(&mut state.theme.active.opacity.tab_bar_alpha, 0.25..=1.0));
            ui.end_row();
        });
    });

    panel_section_card(ui, "Panel & Canvas Background Images", |ui| {
        let mut clear_cache = false;
        let pick_bg_img = |title: &str| -> Option<String> {
            rfd::FileDialog::new()
                .set_title(title)
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
                .map(|p| p.to_string_lossy().into_owned())
        };

        egui::Grid::new("bg_images_grid").num_columns(2).show(ui, |ui| {
            ui.label("Global Panel Image:");
            ui.horizontal(|ui| {
                let mut cur = state.theme.active.backgrounds.global_panel_image.clone().unwrap_or_default();
                if ui.add(egui::TextEdit::singleline(&mut cur).desired_width(140.0).hint_text("None")).changed() {
                    state.theme.active.backgrounds.global_panel_image = (!cur.trim().is_empty()).then_some(cur);
                    clear_cache = true;
                }
                if ui.small_button("Browse...").clicked() {
                    if let Some(p) = pick_bg_img("Choose Global Panel Background Image") {
                        state.theme.active.backgrounds.global_panel_image = Some(p);
                        clear_cache = true;
                    }
                }
                if state.theme.active.backgrounds.global_panel_image.is_some()
                    && danger_icon_button(ui, IconKind::Close, 18.0, "Clear global panel image").clicked()
                {
                    state.theme.active.backgrounds.global_panel_image = None;
                    clear_cache = true;
                }
            });
            ui.end_row();

            ui.label("Canvas Background Image:");
            ui.horizontal(|ui| {
                let mut cur = state.theme.active.backgrounds.canvas_image.clone().unwrap_or_default();
                if ui.add(egui::TextEdit::singleline(&mut cur).desired_width(140.0).hint_text("None")).changed() {
                    state.theme.active.backgrounds.canvas_image = (!cur.trim().is_empty()).then_some(cur);
                    clear_cache = true;
                }
                if ui.small_button("Browse...").clicked() {
                    if let Some(p) = pick_bg_img("Choose Document Canvas Background Image") {
                        state.theme.active.backgrounds.canvas_image = Some(p);
                        clear_cache = true;
                    }
                }
                if state.theme.active.backgrounds.canvas_image.is_some()
                    && danger_icon_button(ui, IconKind::Close, 18.0, "Clear canvas background image").clicked()
                {
                    state.theme.active.backgrounds.canvas_image = None;
                    clear_cache = true;
                }
            });
            ui.end_row();

            ui.label("Per-Panel Image:");
            ui.horizontal_wrapped(|ui| {
                let sel_pid_id = ui.scope_id().with("bg_target_panel");
                let mut sel_panel = ui
                    .data_mut(|d| d.get_temp::<PanelId>(sel_pid_id))
                    .unwrap_or(PanelId::Pages);
                egui::ComboBox::from_id_salt("bg_panel_combo")
                    .selected_text(sel_panel.title())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for &p in PanelId::all_dockable() {
                            if ui.selectable_value(&mut sel_panel, p, p.title()).clicked() {
                                ui.data_mut(|d| d.insert_temp(sel_pid_id, sel_panel));
                            }
                        }
                    });
                let key = format!("{sel_panel:?}");
                if ui.small_button("Set Image...").clicked() {
                    if let Some(p) = pick_bg_img(&format!("Background for {}", sel_panel.title())) {
                        state.theme.active.backgrounds.per_panel_images.insert(key.clone(), p);
                        clear_cache = true;
                    }
                }
                if state.theme.active.backgrounds.per_panel_images.contains_key(&key)
                    && danger_icon_button(ui, IconKind::Close, 18.0, "Remove per-panel background").clicked()
                {
                    state.theme.active.backgrounds.per_panel_images.remove(&key);
                    clear_cache = true;
                }
            });
            ui.end_row();

            ui.label("Fit Mode:");
            egui::ComboBox::from_id_salt("bg_fit_combo")
                .selected_text(state.theme.active.backgrounds.fit.label())
                .show_ui(ui, |ui| {
                    for f in [
                        BackgroundFit::Cover,
                        BackgroundFit::Contain,
                        BackgroundFit::Tile,
                        BackgroundFit::Stretch,
                    ] {
                        ui.selectable_value(&mut state.theme.active.backgrounds.fit, f, f.label());
                    }
                });
            ui.end_row();

            ui.label("Image Opacity:");
            ui.add(egui::Slider::new(&mut state.theme.active.backgrounds.image_opacity, 0.0..=1.0));
            ui.end_row();

            ui.label("Readability Scrim:");
            ui.add(egui::Slider::new(&mut state.theme.active.backgrounds.scrim_opacity, 0.0..=0.95));
            ui.end_row();
        });
        if clear_cache {
            state.theme.clear_bg_texture_cache();
        }
    });

    panel_section_card(ui, "Complete Color Palette", |ui| {
        egui::CollapsingHeader::new("Customize All Theme Colors (RGBA / Hex)")
            .default_open(false)
            .show(ui, |ui| {
                let fb_panel = state.theme.active.colors.panel_bg.clone();
                let fb_alt = state.theme.active.colors.surface_alt.clone();
                let fb_tb = state.theme.active.colors.toolbar_bg.clone();
                let fb_muted = state.theme.active.colors.text_muted.clone();
                let fb_danger = state.theme.active.colors.danger.clone();

                egui::Grid::new("full_palette_grid").num_columns(2).show(ui, |ui| {
                    let c = &mut state.theme.active.colors;
                    edit_hex_color(ui, "Canvas BG:", &mut c.canvas_bg, "#14161A");
                    edit_hex_color(ui, "Panel BG:", &mut c.panel_bg, "#1B1E24");
                    edit_hex_color(ui, "Surface Card BG:", &mut c.surface_bg, "#22262E");
                    edit_hex_color(ui, "Surface Alt BG:", &mut c.surface_alt, "#2A303A");
                    edit_hex_color(ui, "Toolbar BG:", &mut c.toolbar_bg, "#181B20");
                    edit_hex_color(ui, "Header BG:", &mut c.header_bg, &fb_tb);
                    edit_hex_color(ui, "Hover Fill:", &mut c.hover_fill, &fb_alt);
                    edit_hex_color(ui, "Border:", &mut c.border, "#343B48");
                    edit_hex_color(ui, "Strong Border:", &mut c.border_strong, "#4B5568");
                    edit_hex_color(ui, "Primary Text:", &mut c.text_primary, "#E6E9EF");
                    edit_hex_color(ui, "Muted Text:", &mut c.text_muted, "#98A2B3");
                    edit_hex_color(ui, "Accent:", &mut c.accent, "#3B82F6");
                    edit_hex_color(ui, "Accent Hover:", &mut c.accent_hover, "#60A5FA");
                    edit_hex_color(ui, "Selection Fill:", &mut c.selection_fill, "#3B82F633");
                    edit_hex_color(ui, "Selection Stroke:", &mut c.selection_stroke, "#60A5FA");
                    edit_hex_color(ui, "Tab Active BG:", &mut c.tab_active_bg, &fb_alt);
                    edit_hex_color(ui, "Tab Inactive BG:", &mut c.tab_inactive_bg, &fb_panel);
                    edit_hex_color(ui, "Ruler BG:", &mut c.ruler_bg, &fb_panel);
                    edit_hex_color(ui, "Ruler FG:", &mut c.ruler_fg, &fb_muted);
                    edit_hex_color(ui, "Danger / Delete:", &mut c.danger, "#EF4444");
                    edit_hex_color(ui, "Danger Hover:", &mut c.danger_hover, &fb_danger);
                    edit_hex_color(ui, "Warning:", &mut c.warning, "#F59E0B");
                    edit_hex_color(ui, "Success:", &mut c.success, "#22C55E");
                });
            });
    });

    panel_section_card(ui, "Geometry, Spacing & Typography", |ui| {
        egui::Grid::new("metrics_font_prefs").num_columns(2).show(ui, |ui| {
            ui.label("Base Rounding:");
            ui.add(egui::Slider::new(&mut state.theme.active.metrics.rounding, 0.0..=12.0));
            ui.end_row();
            ui.label("Button Rounding:");
            ui.add(egui::Slider::new(&mut state.theme.active.metrics.button_rounding, 0.0..=12.0));
            ui.end_row();
            ui.label("Window Rounding:");
            ui.add(egui::Slider::new(&mut state.theme.active.metrics.window_rounding, 0.0..=14.0));
            ui.end_row();
            ui.label("Border Width:");
            ui.add(egui::Slider::new(&mut state.theme.active.metrics.border_width, 0.5..=2.5));
            ui.end_row();
            ui.label("Item Spacing X / Y:");
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut state.theme.active.metrics.spacing, 2.0..=14.0));
                ui.add(egui::Slider::new(&mut state.theme.active.metrics.item_spacing_y, 2.0..=12.0));
            });
            ui.end_row();
            ui.label("Tab Bar Height:");
            ui.add(egui::Slider::new(&mut state.theme.active.metrics.tab_bar_height, 18.0..=34.0));
            ui.end_row();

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

            ui.label("UI / Mono Font Size:");
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut state.theme.active.typography.ui_font_size, 9.0..=24.0));
                ui.add(egui::Slider::new(&mut state.theme.active.typography.mono_font_size, 9.0..=22.0));
            });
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
    });

    panel_section_card(ui, "Zoom & Memory Budget", |ui| {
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
    });

    panel_section_card(ui, "Rulers & 1:1 Real-Life Physical Scale", |ui| {
        show_ruler_calibration_widget(ui, state);
    });

    // Drop-in Mods Manager
    panel_section_card(ui, &format!("Drop-in Mods ({})", state.mods.len()), |ui| {
        let mods_dir = crate::theme::portable_root().join("mods");
        ui.horizontal_wrapped(|ui| {
            if small_icon_button(
                ui,
                IconKind::Mods,
                "Rescan Mods",
                false,
                accent,
                "Reload folder & single-file .json mods from ./mods/",
            )
            .clicked()
            {
                state.rescan_mods();
            }
            if ui.small_button("Open Mods Folder").clicked() {
                let _ = std::fs::create_dir_all(&mods_dir);
                #[cfg(target_os = "windows")]
                let _ = std::process::Command::new("explorer").arg(&mods_dir).spawn();
            }
            ui.small(format!("Drop <mod>/mod.json or <mod>.json into {}", mods_dir.display()));
        });

        let mods_snap = state.mods.clone();
        let mut toggle_mod: Option<String> = None;
        let mut run_steps: Option<Vec<String>> = None;

        if mods_snap.is_empty() {
            ui.small("No mods currently found in ./mods/.");
        } else {
            for m in &mods_snap {
                let is_enabled = !state.disabled_mods.contains(&m.manifest.id);
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let mut en = is_enabled;
                    if ui
                        .checkbox(&mut en, format!("{} v{}", m.manifest.name, m.manifest.version))
                        .changed()
                    {
                        toggle_mod = Some(m.manifest.id.clone());
                    }
                    if !m.manifest.author.is_empty() {
                        ui.small(format!("by {}", m.manifest.author));
                    }
                    if !m.resolved_themes.is_empty() {
                        ui.small(format!("· {} theme(s)", m.resolved_themes.len()));
                    }
                });
                if !m.manifest.description.is_empty() {
                    ui.small(&m.manifest.description);
                }
                if is_enabled && !m.manifest.actions.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for act in &m.manifest.actions {
                            if ui
                                .small_button(&act.label)
                                .on_hover_text(&act.description)
                                .clicked()
                            {
                                run_steps = Some(act.steps.clone());
                            }
                        }
                    });
                }
            }
        }
        if let Some(mid) = toggle_mod {
            if state.disabled_mods.contains(&mid) {
                state.disabled_mods.remove(&mid);
            } else {
                state.disabled_mods.insert(mid);
            }
            state.save_display_prefs();
            state.rescan_mods();
        }
        if let Some(steps) = run_steps {
            for step in steps {
                crate::panels::guide_about::execute_command_id(state, &step);
            }
        }
    });

    panel_section_card(ui, "Shortcuts, Startup & Help", |ui| {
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
        ui.add_space(4.0);
        ui.strong("Presentation & Fullscreen");
        if ui
            .checkbox(
                &mut state.start_fullscreen,
                "Launch in Fullscreen by default",
            )
            .on_hover_text("Open pede-ef directly in OS fullscreen mode on startup")
            .changed()
        {
            state.save_display_prefs();
        }
        if ui
            .checkbox(
                &mut state.auto_present_on_open,
                "Auto-start Presentation when opening PDF from CLI",
            )
            .on_hover_text("When launched with a PDF file argument, jump straight into fullscreen Presentation Mode")
            .changed()
        {
            state.save_display_prefs();
        }
        egui::Grid::new("presentation_defaults_grid")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Default Backdrop:");
                egui::ComboBox::from_id_salt("settings_pres_backdrop_combo")
                    .selected_text(state.presentation.backdrop.label())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for b in crate::presentation::PresentationBackdrop::ALL {
                            if ui
                                .selectable_value(&mut state.presentation.backdrop, b, b.label())
                                .changed()
                            {
                                state.save_display_prefs();
                            }
                        }
                    });
                ui.end_row();
                ui.label("Default Transition:");
                egui::ComboBox::from_id_salt("settings_pres_transition_combo")
                    .selected_text(state.presentation.transition.label())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for t in crate::presentation::SlideTransition::ALL {
                            if ui
                                .selectable_value(&mut state.presentation.transition, t, t.label())
                                .changed()
                            {
                                state.save_display_prefs();
                            }
                        }
                    });
                ui.end_row();
            });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if small_icon_button(
                ui,
                IconKind::Keyboard,
                "Customize Shortcuts...",
                false,
                accent,
                "Open Keyboard Shortcuts customization panel",
            )
            .clicked()
            {
                state.focus_panel(PanelId::Shortcuts);
            }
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
    });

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
                for &u in &RulerUnit::ALL {
                    if ui.selectable_value(&mut state.ruler_unit, u, u.label()).clicked() {
                        state.save_display_prefs();
                    }
                }
            });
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
        if ui.button("Auto-Detect OS").clicked() {
            if let Some(d) = detect_monitor_physical_ppi() {
                state.monitor_physical_ppi = d;
                state.save_display_prefs();
                state.log(format!("Detected monitor physical PPI: {d:.1}"));
            } else {
                state.log("OS did not report physical monitor dimensions; use the 50 mm bar below.");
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
}
