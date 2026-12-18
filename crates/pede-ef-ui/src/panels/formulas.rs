use crate::canvas::copy_text_to_clipboard;
use crate::icons::{danger_icon_button, small_icon_button, tool_button, IconKind};
use crate::state::{ActiveTool, AppState};
use crate::theme::to_color32;
use crate::widgets::{panel_empty_state, panel_section_card, panel_toolbar_bar};
use eframe::egui;
use pede_ef_core::ops::formulas::{
    format_formula, latex_to_svg, latex_to_unicode, ExtractedFormula, FormulaFormat,
};
use pede_ef_core::ops::svg::{add_svg_to_page, SvgPlacement};

pub fn show_formulas_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let has_doc = state.handle.is_some();

    panel_toolbar_bar(ui, |ui| {
        let active_box = state.active_tool == ActiveTool::BoxFormulaExtract;
        if ui
            .add_enabled(
                has_doc,
                egui::Button::new(if active_box {
                    "Drawing Formula Box..."
                } else {
                    "Box Extract Formula"
                })
                .selected(active_box),
            )
            .on_hover_text("Draw a box around an equation or formula on the page to extract it")
            .clicked()
        {
            state.active_tool = if active_box {
                ActiveTool::Select
            } else {
                ActiveTool::BoxFormulaExtract
            };
        }

        if ui
            .add_enabled(has_doc, egui::Button::new("Scan Active Page"))
            .on_hover_text("Detect mathematical equations on the current page")
            .clicked()
        {
            let pg = state.active_page;
            state.extract_formulas_for_page(pg, None, false);
        }

        if ui
            .add_enabled(
                has_doc && state.selection_union_bounds_pt().is_some(),
                egui::Button::new("From Selection"),
            )
            .on_hover_text("Reconstruct formula from selected text objects")
            .clicked()
        {
            if let Some(b) = state.selection_union_bounds_pt() {
                let pg = state.active_page;
                state.extract_formulas_for_page(pg, Some(b), true);
            }
        }

        if small_icon_button(
            ui,
            IconKind::Plus,
            "New",
            false,
            accent,
            "Create blank formula editor",
        )
        .clicked()
        {
            let id = state.next_formula_id;
            state.next_formula_id += 1;
            state.extracted_formulas.push(ExtractedFormula {
                id,
                title: format!("Formula {id}"),
                page_index: state.active_page,
                region_pt: [96.0, 620.0, 180.0, 36.0],
                latex: "\\frac{-b \\pm \\sqrt{b^{2} - 4ac}}{2a}".into(),
                raw_text: String::new(),
            });
            state.active_formula_idx = state.extracted_formulas.len() - 1;
        }
    });

    if state.extracted_formulas.is_empty() {
        panel_empty_state(
            ui,
            "No extracted formulas open",
            "Use Box Extract Formula on the canvas, Scan Active Page, or click New.",
        );
        if tool_button(
            ui,
            IconKind::Formula,
            "New Sample Formula",
            false,
            accent,
            "Open a sample LaTeX quadratic formula to edit and export",
        )
        .clicked()
        {
            let id = state.next_formula_id;
            state.next_formula_id += 1;
            state.extracted_formulas.push(ExtractedFormula {
                id,
                title: "Quadratic Formula".into(),
                page_index: state.active_page,
                region_pt: [96.0, 620.0, 180.0, 36.0],
                latex: "x = \\frac{-b \\pm \\sqrt{b^{2} - 4ac}}{2a}".into(),
                raw_text: String::new(),
            });
            state.active_formula_idx = 0;
        }
        return;
    }

    // Tabs for extracted formulas
    let mut close_idx: Option<usize> = None;
    let cur = state.active_formula_idx.min(state.extracted_formulas.len() - 1);
    state.active_formula_idx = cur;
    ui.horizontal_wrapped(|ui| {
        for (idx, f) in state.extracted_formulas.iter().enumerate() {
            let active = idx == cur;
            let frame = egui::Frame::NONE
                .fill(if active {
                    accent.linear_multiply(0.22)
                } else {
                    ui.visuals().widgets.inactive.weak_bg_fill
                })
                .stroke(egui::Stroke::new(
                    1.0,
                    if active {
                        accent
                    } else {
                        ui.visuals().widgets.noninteractive.bg_stroke.color
                    },
                ))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(6, 3));
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(active, &f.title).clicked() {
                        state.active_formula_idx = idx;
                    }
                    if danger_icon_button(ui, IconKind::Close, 16.0, "Close formula").clicked() {
                        close_idx = Some(idx);
                    }
                });
            });
        }
    });
    if let Some(rm) = close_idx {
        state.extracted_formulas.remove(rm);
        if state.extracted_formulas.is_empty() {
            state.active_formula_idx = 0;
            return;
        }
        state.active_formula_idx = state
            .active_formula_idx
            .min(state.extracted_formulas.len() - 1);
    }

    let f_idx = state.active_formula_idx;
    ui.add_space(4.0);

    // Preview card (rendered Unicode + visual fraction bar hint)
    let latex_preview = state.extracted_formulas[f_idx].latex.clone();
    let unicode_render = latex_to_unicode(&latex_preview);
    panel_section_card(ui, "Live Rendered Preview", |ui| {
        ui.horizontal(|ui| {
            ui.small("Title:");
            ui.add(
                egui::TextEdit::singleline(&mut state.extracted_formulas[f_idx].title)
                    .desired_width(160.0),
            );
            ui.small(format!(
                "Source P{}",
                state.extracted_formulas[f_idx].page_index + 1
            ));
        });
        let bg = to_color32(&state.theme.active.colors.surface_alt);
        egui::Frame::NONE
            .fill(bg)
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(12, 14))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(if unicode_render.trim().is_empty() {
                            "(empty)"
                        } else {
                            &unicode_render
                        })
                        .size(20.0)
                        .strong(),
                    );
                });
            });
    });

    // Editable LaTeX + quick symbols
    panel_section_card(ui, "Edit Formula Source (LaTeX)", |ui| {
        ui.horizontal_wrapped(|ui| {
            for (lbl, snippet) in [
                ("a/b", "\\frac{}{}"),
                ("x^n", "^{}"),
                ("x_i", "_{}"),
                ("sqrt", "\\sqrt{}"),
                ("sum", "\\sum_{i=1}^{n} "),
                ("int", "\\int_{a}^{b} "),
                ("alpha", "\\alpha "),
                ("pi", "\\pi "),
                ("+-", "\\pm "),
                ("<=", "\\le "),
                (">=", "\\ge "),
                ("!=", "\\neq "),
            ] {
                if ui.small_button(lbl).clicked() {
                    state.extracted_formulas[f_idx].latex.push_str(snippet);
                }
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut state.extracted_formulas[f_idx].latex)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .font(egui::FontId::monospace(13.0)),
        );
    });

    // Format conversion & PDF insertion
    let cur_latex = state.extracted_formulas[f_idx].latex.clone();
    let converted = format_formula(&cur_latex, state.formula_export_format);

    panel_section_card(ui, "Convert, Copy & Export", |ui| {
        ui.horizontal_wrapped(|ui| {
            for &fmt in FormulaFormat::all() {
                ui.selectable_value(&mut state.formula_export_format, fmt, fmt.label());
            }
        });
        ui.add_space(4.0);
        let mut preview_buf = converted.clone();
        ui.add(
            egui::TextEdit::multiline(&mut preview_buf)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .font(egui::FontId::monospace(12.0)),
        );
        ui.horizontal_wrapped(|ui| {
            if small_icon_button(
                ui,
                IconKind::Copy,
                &format!("Copy {}", state.formula_export_format.label()),
                false,
                accent,
                "Copy converted formula to clipboard",
            )
            .clicked()
            {
                copy_text_to_clipboard(state, &converted, state.formula_export_format.label());
            }
            if ui.small_button("Save File...").clicked() {
                let ext = state.formula_export_format.extension();
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(state.formula_export_format.label(), &[ext])
                    .set_file_name(format!("formula.{ext}"))
                    .save_file()
                {
                    match std::fs::write(&path, &converted) {
                        Ok(()) => state.log(format!("Saved formula to {}", path.display())),
                        Err(e) => state.log(format!("Save failed: {e}")),
                    }
                }
            }
            if ui
                .add_enabled(has_doc, egui::Button::new("Insert Formula SVG on Page"))
                .on_hover_text("Stamp the rendered SVG formula onto the current PDF page")
                .clicked()
            {
                let svg_markup = latex_to_svg(&cur_latex, 20.0, "#111827");
                let reg = state.extracted_formulas[f_idx].region_pt;
                let before = state.snapshot_before_mutation();
                let page = state.active_page;
                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                    match add_svg_to_page(
                        doc,
                        page,
                        &svg_markup,
                        SvgPlacement {
                            x_pt: reg[0],
                            y_pt: reg[1],
                            width_pt: Some(reg[2].max(140.0)),
                            height_pt: Some(reg[3].max(36.0)),
                        },
                    ) {
                        Ok((w, h)) => state.commit_mutation(format!("Inserted formula SVG ({w:.0}x{h:.0}pt)"), before),
                        Err(e) => state.log(format!("Insert formula SVG failed: {e}")),
                    }
                }
            }
        });
    });
}
