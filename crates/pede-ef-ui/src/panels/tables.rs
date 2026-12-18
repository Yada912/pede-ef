use crate::canvas::copy_text_to_clipboard;
use crate::icons::{danger_icon_button, small_icon_button, tool_button, IconKind};
use crate::state::{ActiveTool, AppState};
use crate::theme::to_color32;
use crate::widgets::{panel_empty_state, panel_section_card, panel_toolbar_bar};
use eframe::egui;
use pede_ef_core::ops::tables::{
    stitch_tables, table_to_csv, table_to_html, table_to_json, table_to_markdown, table_to_tsv,
    table_to_xlsx_bytes, ExtractedTable, TableDetectionMode,
};
use std::collections::{BTreeMap, BTreeSet};

pub fn show_tables_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let has_doc = state.handle.is_some();
    let total_pages = state.page_count().max(1);

    panel_toolbar_bar(ui, |ui| {
        let box_active = state.active_tool == ActiveTool::BoxTableExtract;
        if ui
            .add_enabled(
                has_doc,
                egui::Button::new(if box_active {
                    "Drawing Table Box..."
                } else {
                    "Box Extract Table"
                })
                .selected(box_active),
            )
            .on_hover_text("Draw a box around a table on any page to extract it into a spreadsheet")
            .clicked()
        {
            state.active_tool = if box_active {
                ActiveTool::Select
            } else {
                ActiveTool::BoxTableExtract
            };
        }

        if ui
            .add_enabled(has_doc, egui::Button::new("Detect Active Page"))
            .on_hover_text("Automatically detect tables on the current page")
            .clicked()
        {
            let pg = state.active_page;
            state.extract_tables_for_pages(&[pg], None, false);
        }

        if ui
            .add_enabled(has_doc, egui::Button::new("Detect Page Range"))
            .on_hover_text("Scan page range and optionally stitch multi-page tables automatically")
            .clicked()
        {
            let s = state.table_range_start.clamp(1, total_pages) - 1;
            let e = state.table_range_end.clamp(s + 1, total_pages) - 1;
            let pages: Vec<usize> = (s..=e).collect();
            state.extract_tables_for_pages(&pages, None, false);
        }

        if ui
            .add_enabled(
                has_doc && state.selection_union_bounds_pt().is_some(),
                egui::Button::new("From Selection"),
            )
            .on_hover_text("Extract text inside the currently selected canvas bounding box")
            .clicked()
        {
            if let Some(b) = state.selection_union_bounds_pt() {
                let pg = state.active_page;
                state.extract_tables_for_pages(&[pg], Some(b), true);
            }
        }
    });

    // Page range & multi-page stitching options
    panel_section_card(ui, "Extraction Options", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut state.table_merge_multipage,
                "Stitch consecutive multi-page tables",
            )
            .on_hover_text(
                "Automatically merges tables that continue across consecutive pages and skips duplicate headers",
            );
            ui.separator();
            ui.small("Range:");
            let mut s1 = state.table_range_start.clamp(1, total_pages);
            let mut e1 = state.table_range_end.clamp(s1, total_pages);
            ui.add(egui::DragValue::new(&mut s1).range(1..=total_pages).prefix("From P"));
            ui.add(egui::DragValue::new(&mut e1).range(s1..=total_pages).prefix("To P"));
            state.table_range_start = s1;
            state.table_range_end = e1;
        });
    });

    if state.extracted_tables.is_empty() {
        panel_empty_state(
            ui,
            "No extracted tables open",
            "Use Box Extract Table on the canvas or Detect Active Page / Page Range above.",
        );
        if tool_button(
            ui,
            IconKind::Table,
            "Create Blank Spreadsheet",
            false,
            accent,
            "Start an empty editable spreadsheet table",
        )
        .clicked()
        {
            let id = state.next_table_id;
            state.next_table_id += 1;
            state.extracted_tables.push(ExtractedTable {
                id,
                title: format!("Sheet {id}"),
                page_start: state.active_page,
                page_end: state.active_page,
                col_bounds_pt: vec![],
                headers: vec!["Col A".into(), "Col B".into(), "Col C".into()],
                rows: vec![vec![String::new(); 3], vec![String::new(); 3]],
                region_pt: None,
                merged_pages: vec![],
                merges: vec![],
                detection_mode: TableDetectionMode::LayoutHeuristic,
            });
            state.active_table_idx = state.extracted_tables.len() - 1;
        }
        return;
    }

    // Separate tab bar for every extracted table/sheet
    let mut close_idx: Option<usize> = None;
    let cur_idx = state.active_table_idx.min(state.extracted_tables.len() - 1);
    state.active_table_idx = cur_idx;

    ui.horizontal_wrapped(|ui| {
        for (idx, tbl) in state.extracted_tables.iter().enumerate() {
            let active = idx == cur_idx;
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
                    if ui.selectable_label(active, &tbl.title).clicked() {
                        state.active_table_idx = idx;
                    }
                    if danger_icon_button(ui, IconKind::Close, 16.0, "Close table tab").clicked() {
                        close_idx = Some(idx);
                    }
                });
            });
        }
    });
    if let Some(rm) = close_idx {
        state.extracted_tables.remove(rm);
        if state.extracted_tables.is_empty() {
            state.active_table_idx = 0;
            return;
        }
        state.active_table_idx = state.active_table_idx.min(state.extracted_tables.len() - 1);
    }

    let idx = state.active_table_idx;
    let can_stitch_next = idx + 1 < state.extracted_tables.len();

    ui.add_space(4.0);
    // Table editing + stitching toolbar
    let mut stitch_requested = false;
    let mut export_action: Option<&'static str> = None;
    let mut copy_action: Option<&'static str> = None;
    let mut save_xlsx = false;

    panel_section_card(ui, "Spreadsheet Actions & Export", |ui| {
        let tbl = &mut state.extracted_tables[idx];
        tbl.normalize_grid();
        ui.horizontal_wrapped(|ui| {
            ui.small("Title:");
            ui.add(egui::TextEdit::singleline(&mut tbl.title).desired_width(140.0));
            let pages_lbl = if tbl.page_start == tbl.page_end {
                format!("P{}", tbl.page_start + 1)
            } else {
                format!("P{}-{}", tbl.page_start + 1, tbl.page_end + 1)
            };
            ui.small(format!(
                "{pages_lbl} · {} · {} cols × {} rows",
                tbl.detection_mode.label(),
                tbl.col_count(),
                tbl.rows.len()
            ));
            if !tbl.merges.is_empty() {
                ui.colored_label(
                    accent,
                    egui::RichText::new(format!("{} merged", tbl.merges.len())).small(),
                );
                if ui
                    .small_button("Clear Merges")
                    .on_hover_text("Unmerge all merged cells into independent editable cells")
                    .clicked()
                {
                    tbl.merges.clear();
                }
            }
            if can_stitch_next && ui.small_button("Stitch with Next").clicked() {
                stitch_requested = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("+ Row").clicked() {
                let cols = tbl.col_count();
                tbl.rows.push(vec![String::new(); cols]);
            }
            if tbl.rows.len() > 1 && ui.small_button("- Row").clicked() {
                tbl.rows.pop();
                tbl.normalize_grid();
            }
            if ui.small_button("+ Col").clicked() {
                let n = tbl.headers.len() + 1;
                tbl.headers.push(format!("Col {n}"));
                for r in &mut tbl.rows {
                    r.push(String::new());
                }
            }
            if tbl.col_count() > 1 && ui.small_button("- Col").clicked() {
                tbl.headers.pop();
                for r in &mut tbl.rows {
                    r.pop();
                }
                tbl.normalize_grid();
            }
            if small_icon_button(ui, IconKind::Swap, "Transpose", false, accent, "Swap rows and columns")
                .clicked()
            {
                let old_cols = tbl.col_count();
                let mut all_rows: Vec<Vec<String>> = Vec::with_capacity(1 + tbl.rows.len());
                all_rows.push(tbl.headers.clone());
                all_rows.extend(tbl.rows.clone());
                let new_row_count = old_cols;
                let new_col_count = all_rows.len();
                let mut transposed = vec![vec![String::new(); new_col_count]; new_row_count];
                for (ri, r) in all_rows.iter().enumerate() {
                    for (ci, val) in r.iter().enumerate() {
                        transposed[ci][ri] = val.clone();
                    }
                }
                if let Some(first) = transposed.first().cloned() {
                    tbl.headers = first;
                    tbl.rows = transposed.into_iter().skip(1).collect();
                }
                tbl.merges.clear();
            }
            ui.separator();
            if small_icon_button(ui, IconKind::Copy, "CSV", false, accent, "Copy as CSV").clicked() {
                copy_action = Some("csv");
            }
            if small_icon_button(ui, IconKind::Copy, "TSV", false, accent, "Copy as TSV (Excel paste)")
                .clicked()
            {
                copy_action = Some("tsv");
            }
            if small_icon_button(ui, IconKind::Copy, "MD", false, accent, "Copy as Markdown table")
                .clicked()
            {
                copy_action = Some("md");
            }
            if ui.small_button("Save .xlsx...").clicked() {
                save_xlsx = true;
            }
            if ui.small_button("Save .csv...").clicked() {
                export_action = Some("csv");
            }
            if ui.small_button("Save .json...").clicked() {
                export_action = Some("json");
            }
            if ui.small_button("Save .html...").clicked() {
                export_action = Some("html");
            }
        });
    });

    if stitch_requested && idx + 1 < state.extracted_tables.len() {
        let next_tbl = state.extracted_tables.remove(idx + 1);
        stitch_tables(&mut state.extracted_tables[idx], &next_tbl, true);
        state.log("Stitched continuation table into active sheet");
    }

    if let Some(kind) = copy_action {
        let tbl = &state.extracted_tables[state.active_table_idx];
        let (text, lbl) = match kind {
            "tsv" => (table_to_tsv(tbl), "TSV spreadsheet"),
            "md" => (table_to_markdown(tbl), "Markdown table"),
            _ => (table_to_csv(tbl), "CSV spreadsheet"),
        };
        copy_text_to_clipboard(state, &text, lbl);
    }
    if save_xlsx {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Excel Workbook", &["xlsx"])
            .set_file_name("extracted_tables.xlsx")
            .save_file()
        {
            let refs: Vec<&ExtractedTable> = state.extracted_tables.iter().collect();
            let bytes = table_to_xlsx_bytes(&refs);
            match std::fs::write(&path, bytes) {
                Ok(()) => state.log(format!("Saved workbook to {}", path.display())),
                Err(e) => state.log(format!("Save .xlsx failed: {e}")),
            }
        }
    }
    if let Some(kind) = export_action {
        let tbl = &state.extracted_tables[state.active_table_idx];
        let (ext, label, content) = match kind {
            "json" => ("json", "JSON", table_to_json(tbl)),
            "html" => ("html", "HTML", table_to_html(tbl)),
            _ => ("csv", "CSV", table_to_csv(tbl)),
        };
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(label, &[ext])
            .set_file_name(format!("table.{ext}"))
            .save_file()
        {
            match std::fs::write(&path, content) {
                Ok(()) => state.log(format!("Saved {label} table to {}", path.display())),
                Err(e) => state.log(format!("Save failed: {e}")),
            }
        }
    }

    // Editable scrollable grid with merged cell indicators
    panel_section_card(ui, "Spreadsheet Grid", |ui| {
        let tbl = &mut state.extracted_tables[state.active_table_idx];
        let mut anchors: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
        let mut covered: BTreeSet<(usize, usize)> = BTreeSet::new();
        for m in &tbl.merges {
            anchors.insert((m.row, m.col), (m.rowspan, m.colspan));
            for rr in m.row..m.row + m.rowspan {
                for cc in m.col..m.col + m.colspan {
                    if rr != m.row || cc != m.col {
                        covered.insert((rr, cc));
                    }
                }
            }
        }
        egui::ScrollArea::both()
            .id_salt(("table_grid_scroll", tbl.id))
            .max_height(380.0)
            .show(ui, |ui| {
                egui::Grid::new(("table_edit_grid", tbl.id))
                    .striped(true)
                    .min_col_width(86.0)
                    .show(ui, |ui| {
                        ui.strong("#");
                        for (ci, hdr) in tbl.headers.iter_mut().enumerate() {
                            ui.push_id(("hdr", ci), |ui| {
                                if covered.contains(&(0, ci)) {
                                    ui.label(egui::RichText::new("↳ merged").weak().small());
                                } else if let Some(&(rs, cs)) = anchors.get(&(0, ci)) {
                                    ui.vertical(|ui| {
                                        ui.colored_label(
                                            accent,
                                            egui::RichText::new(format!("Merged {rs}×{cs}")).small(),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(hdr)
                                                .desired_width(110.0)
                                                .font(egui::FontId::proportional(12.5)),
                                        );
                                    });
                                } else {
                                    ui.add(
                                        egui::TextEdit::singleline(hdr)
                                            .desired_width(110.0)
                                            .font(egui::FontId::proportional(12.5)),
                                    );
                                }
                            });
                        }
                        ui.end_row();

                        for (ri, row) in tbl.rows.iter_mut().enumerate() {
                            let gr = ri + 1;
                            ui.small(format!("{}", ri + 1));
                            for (ci, cell) in row.iter_mut().enumerate() {
                                ui.push_id(("cell", ri, ci), |ui| {
                                    if covered.contains(&(gr, ci)) {
                                        ui.label(egui::RichText::new("↳ merged").weak().small());
                                    } else if let Some(&(rs, cs)) = anchors.get(&(gr, ci)) {
                                        ui.vertical(|ui| {
                                            ui.colored_label(
                                                accent,
                                                egui::RichText::new(format!("Merged {rs}×{cs}")).small(),
                                            );
                                            ui.add(egui::TextEdit::singleline(cell).desired_width(110.0));
                                        });
                                    } else {
                                        ui.add(egui::TextEdit::singleline(cell).desired_width(110.0));
                                    }
                                });
                            }
                            ui.end_row();
                        }
                    });
            });
    });
}
