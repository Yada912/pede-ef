use crate::icons::{danger_icon_button, small_icon_button, IconKind};
use crate::panels::guide_about::SEARCH_COMMANDS;
use crate::shortcuts::{capture_pressed_chord, KeyChord};
use crate::state::AppState;
use crate::theme::to_color32;
use crate::widgets::{panel_section_card, panel_toolbar_bar};
use eframe::egui;
use std::collections::BTreeMap;

pub fn show_shortcuts_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let save_path = crate::theme::portable_root().join("shortcuts.json");

    let filter_id = ui.scope_id().with("shortcuts_filter");
    let custom_lbl_id = ui.scope_id().with("custom_sc_lbl");
    let custom_cmd_id = ui.scope_id().with("custom_sc_cmd");
    let custom_chord_id = ui.scope_id().with("custom_sc_chord");

    let mut filter = ui.data_mut(|d| d.get_temp::<String>(filter_id)).unwrap_or_default();
    let mut custom_lbl = ui
        .data_mut(|d| d.get_temp::<String>(custom_lbl_id))
        .unwrap_or_else(|| "Custom Action".into());
    let mut custom_cmd = ui
        .data_mut(|d| d.get_temp::<String>(custom_cmd_id))
        .unwrap_or_else(|| "focus_tables".into());
    let mut custom_chord = ui
        .data_mut(|d| d.get_temp::<String>(custom_chord_id))
        .unwrap_or_else(|| "Ctrl+Alt+1".into());

    // Capture live key press while recording any shortcut entry
    if let Some(rec_id) = state.recording_shortcut_id.clone() {
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            state.recording_shortcut_id = None;
        } else if let Some(chord) = capture_pressed_chord(ui.ctx()) {
            state.shortcuts.set_chord(&rec_id, Some(chord));
            state.shortcuts.save(&save_path);
            state.recording_shortcut_id = None;
        }
    }

    panel_toolbar_bar(ui, |ui| {
        ui.small("Filter:");
        if ui
            .add(
                egui::TextEdit::singleline(&mut filter)
                    .desired_width((ui.available_width() - 160.0).clamp(100.0, 220.0))
                    .hint_text("Search action or key..."),
            )
            .changed()
        {
            ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
        }
        if !filter.is_empty()
            && danger_icon_button(ui, IconKind::Close, 18.0, "Clear filter").clicked()
        {
            filter.clear();
            ui.data_mut(|d| d.insert_temp(filter_id, String::new()));
        }
        if small_icon_button(
            ui,
            IconKind::Keyboard,
            "Reset All",
            false,
            accent,
            "Restore all built-in default shortcuts",
        )
        .clicked()
        {
            state.shortcuts.reset_all_defaults();
            state.shortcuts.save(&save_path);
            state.log("Reset all shortcuts to defaults");
        }
    });

    // Add Custom Shortcut builder
    panel_section_card(ui, "Add Custom Shortcut", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.small("Label:");
            if ui
                .add(egui::TextEdit::singleline(&mut custom_lbl).desired_width(110.0))
                .changed()
            {
                ui.data_mut(|d| d.insert_temp(custom_lbl_id, custom_lbl.clone()));
            }
            ui.small("Command:");
            egui::ComboBox::from_id_salt("custom_shortcut_cmd_picker")
                .selected_text(&custom_cmd)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for spec in SEARCH_COMMANDS {
                        let cid = format!("{:?}", spec.id);
                        if ui
                            .selectable_label(custom_cmd == cid, format!("{} ({})", spec.label, spec.category))
                            .clicked()
                        {
                            custom_cmd = cid.clone();
                            custom_lbl = spec.label.to_string();
                            ui.data_mut(|d| {
                                d.insert_temp(custom_cmd_id, custom_cmd.clone());
                                d.insert_temp(custom_lbl_id, custom_lbl.clone());
                            });
                        }
                    }
                    for m in &state.mods {
                        if !state.disabled_mods.contains(&m.manifest.id) {
                            for act in &m.manifest.actions {
                                let cid = format!("mod:{}:{}", m.manifest.id, act.id);
                                if ui
                                    .selectable_label(custom_cmd == cid, format!("[Mod] {}", act.label))
                                    .clicked()
                                {
                                    custom_cmd = cid.clone();
                                    custom_lbl = act.label.clone();
                                    ui.data_mut(|d| {
                                        d.insert_temp(custom_cmd_id, custom_cmd.clone());
                                        d.insert_temp(custom_lbl_id, custom_lbl.clone());
                                    });
                                }
                            }
                        }
                    }
                });
            ui.small("Keys:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut custom_chord)
                        .desired_width(96.0)
                        .hint_text("Ctrl+Alt+T"),
                )
                .changed()
            {
                ui.data_mut(|d| d.insert_temp(custom_chord_id, custom_chord.clone()));
            }
            if small_icon_button(
                ui,
                IconKind::Plus,
                "Add",
                false,
                accent,
                "Bind this custom shortcut and save",
            )
            .clicked()
            {
                if let Some(ch) = KeyChord::parse_str(&custom_chord) {
                    let lbl = if custom_lbl.trim().is_empty() {
                        custom_cmd.clone()
                    } else {
                        custom_lbl.clone()
                    };
                    state.shortcuts.add_custom_shortcut(lbl, custom_cmd.clone(), ch);
                    state.shortcuts.save(&save_path);
                    state.log(format!("Added custom shortcut {} -> {}", custom_chord, custom_cmd));
                } else {
                    state.log("Invalid shortcut format (example: Ctrl+Alt+T or Shift+F5)");
                }
            }
        });
    });

    // Categorized shortcut entries
    let q = filter.trim().to_ascii_lowercase();
    let mut grouped: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, e) in state.shortcuts.entries.iter().enumerate() {
        let key_str = e.chord.as_ref().map(KeyChord::display_string).unwrap_or_default();
        if !q.is_empty()
            && !e.label.to_ascii_lowercase().contains(&q)
            && !e.category.to_ascii_lowercase().contains(&q)
            && !key_str.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        grouped.entry(e.category.clone()).or_default().push(idx);
    }

    let mut set_clear: Option<String> = None;
    let mut set_reset: Option<String> = None;
    let mut remove_custom: Option<String> = None;

    for (cat, idxs) in grouped {
        panel_section_card(ui, &cat, |ui| {
            for idx in idxs {
                let entry = state.shortcuts.entries[idx].clone();
                let is_rec = state.recording_shortcut_id.as_deref() == Some(&entry.id);
                let conflicts = entry
                    .chord
                    .as_ref()
                    .map(|c| state.shortcuts.find_conflicts(&entry.id, c))
                    .unwrap_or_default();

                ui.horizontal(|ui| {
                    ui.label(&entry.label);
                    if !conflicts.is_empty() {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            format!("(Conflicts with {})", conflicts.join(", ")),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if entry.is_custom
                            && danger_icon_button(ui, IconKind::Trash, 18.0, "Delete custom shortcut")
                                .clicked()
                        {
                            remove_custom = Some(entry.id.clone());
                        }
                        if !entry.is_custom
                            && entry.chord != entry.default_chord
                            && ui.small_button("Reset").clicked()
                        {
                            set_reset = Some(entry.id.clone());
                        }
                        if entry.chord.is_some()
                            && danger_icon_button(ui, IconKind::Close, 18.0, "Unbind shortcut")
                                .clicked()
                        {
                            set_clear = Some(entry.id.clone());
                        }
                        let btn_text = if is_rec {
                            "Press keys... (Esc)".to_string()
                        } else {
                            entry
                                .chord
                                .as_ref()
                                .map(KeyChord::display_string)
                                .unwrap_or_else(|| "Unassigned".into())
                        };
                        if ui
                            .add(egui::Button::new(btn_text).selected(is_rec))
                            .on_hover_text("Click and press any key combination to rebind")
                            .clicked()
                        {
                            state.recording_shortcut_id = if is_rec {
                                None
                            } else {
                                Some(entry.id.clone())
                            };
                        }
                    });
                });
            }
        });
    }

    if let Some(id) = set_clear {
        state.shortcuts.set_chord(&id, None);
        state.shortcuts.save(&save_path);
    }
    if let Some(id) = set_reset {
        state.shortcuts.reset_entry(&id);
        state.shortcuts.save(&save_path);
    }
    if let Some(id) = remove_custom {
        state.shortcuts.remove_custom(&id);
        state.shortcuts.save(&save_path);
    }
}
