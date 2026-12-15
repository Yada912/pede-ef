use crate::canvas::copy_text_to_clipboard;
use crate::icons::{draw_icon, icon_button, small_icon_button, IconKind};
use crate::state::{ActiveTool, AppState, MeasureEndpoint, RulerUnit};
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_render::AlignEdge;

pub fn show_measurements_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        draw_icon(ui.painter(), r, IconKind::Ruler, accent);
        ui.heading("Measurements");
    });
    ui.separator();

    ui.horizontal_wrapped(|ui| {
        let m_active = state.active_tool == ActiveTool::Measure;
        if small_icon_button(
            ui,
            IconKind::Ruler,
            if m_active { "Measuring (M)" } else { "Measure (M)" },
            m_active,
            accent,
            "Toggle point-to-point distance measurement tool (M)",
        )
        .clicked()
        {
            state.active_tool = if m_active {
                ActiveTool::Select
            } else {
                ActiveTool::Measure
            };
        }
        if ui
            .selectable_label(state.show_rulers, "Rulers")
            .on_hover_text("Toggle 4-edge rulers across all document views")
            .clicked()
        {
            state.show_rulers = !state.show_rulers;
            state.save_display_prefs();
        }
        egui::ComboBox::from_id_salt("meas_panel_unit_combo")
            .selected_text(state.ruler_unit.label())
            .width(50.0)
            .show_ui(ui, |ui| {
                for u in RulerUnit::ALL {
                    if ui.selectable_value(&mut state.ruler_unit, u, u.label()).changed() {
                        state.save_display_prefs();
                    }
                }
            });
        if ui
            .add_enabled(!state.measure_segments.is_empty(), egui::Button::new("Clear All"))
            .clicked()
        {
            state.measure_segments.clear();
            state.selected_measure_id = None;
            state.measure_anchor_pt = None;
            state.measure_current_pt = None;
        }
    });

    ui.separator();
    ui.strong("Align Selected Measurement to Object");
    ui.horizontal_wrapped(|ui| {
        ui.small("Point:");
        ui.selectable_value(&mut state.measure_align_endpoint, MeasureEndpoint::Start, "Start");
        ui.selectable_value(&mut state.measure_align_endpoint, MeasureEndpoint::End, "End");
        ui.selectable_value(&mut state.measure_align_endpoint, MeasureEndpoint::Both, "Both");
    });

    let has_meas = state.selected_measure_id.is_some();
    let has_obj = state.selection_union_bounds_pt().is_some();
    let can_align = has_meas && has_obj;
    ui.add_enabled_ui(can_align, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (ic, edge, tip) in [
                (IconKind::AlignLeft, AlignEdge::Left, "Align point to object Left edge (Alt+A)"),
                (IconKind::AlignCenterH, AlignEdge::CenterH, "Align point to object Horizontal Center (Alt+H)"),
                (IconKind::AlignRight, AlignEdge::Right, "Align point to object Right edge (Alt+D)"),
                (IconKind::AlignTop, AlignEdge::Top, "Align point to object Top edge (Alt+W)"),
                (IconKind::AlignCenterV, AlignEdge::CenterV, "Align point to object Vertical Center (Alt+V)"),
                (IconKind::AlignBottom, AlignEdge::Bottom, "Align point to object Bottom edge (Alt+S)"),
            ] {
                if icon_button(ui, ic, 22.0, false, accent, tip).clicked() {
                    if state.align_selected_measurement_to_object(edge) {
                        state.log(format!("Aligned measurement ({:?}) to object", edge));
                    }
                }
            }
        });
    });
    if !can_align {
        ui.small("Tip: select both a measurement below and a canvas object, then click Align or press Alt+W/A/S/D/H/V.");
    }

    ui.separator();
    if state.measure_segments.is_empty() {
        ui.weak("No measurements yet. Activate Measure (M) and click two points on a page.");
        return;
    }

    let items = state.measure_segments.clone();
    let mut jump_to: Option<(usize, u64)> = None;
    let mut copy_payload: Option<(String, String)> = None;
    let mut delete_id: Option<u64> = None;

    for seg in items {
        let selected = state.selected_measure_id == Some(seg.id);
        let dx_pt = (seg.end_pt.0 - seg.start_pt.0).abs();
        let dy_pt = (seg.end_pt.1 - seg.start_pt.1).abs();
        let dist_pt = dx_pt.hypot(dy_pt);
        let px_dist = RulerUnit::Px.from_pt(dist_pt);
        let angle = (seg.end_pt.1 - seg.start_pt.1)
            .atan2(seg.end_pt.0 - seg.start_pt.0)
            .to_degrees();
        let formatted = state.ruler_unit.format_val(dist_pt);
        let border = if selected {
            egui::Stroke::new(1.5, accent)
        } else {
            ui.visuals().widgets.noninteractive.bg_stroke
        };

        egui::Frame::NONE
            .stroke(border)
            .corner_radius(4.0)
            .inner_margin(6.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(selected, format!("{} · Page {}", seg.label, seg.page_index + 1))
                        .clicked()
                    {
                        jump_to = Some((seg.page_index, seg.id));
                    }
                    ui.strong(&formatted);
                    ui.small(format!("({px_dist:.1} px)"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_icon_button(ui, IconKind::Trash, "", false, accent, "Delete measurement")
                            .clicked()
                        {
                            delete_id = Some(seg.id);
                        }
                        if small_icon_button(ui, IconKind::Copy, "Copy", false, accent, "Copy value to clipboard")
                            .clicked()
                        {
                            copy_payload = Some((
                                format!("{formatted} ({px_dist:.1} px)"),
                                seg.label.clone(),
                            ));
                        }
                    });
                });
                ui.small(format!(
                    "dX: {} · dY: {} · Angle: {:.1}°",
                    state.ruler_unit.format_val(dx_pt),
                    state.ruler_unit.format_val(dy_pt),
                    angle
                ));
                ui.small(format!(
                    "({:.1}, {:.1}) -> ({:.1}, {:.1}) pt",
                    seg.start_pt.0, seg.start_pt.1, seg.end_pt.0, seg.end_pt.1
                ));
            });
        ui.add_space(4.0);
    }

    if let Some((pg, id)) = jump_to {
        state.selected_measure_id = Some(id);
        if pg != state.active_page {
            state.set_active_page(pg);
        }
    }
    if let Some((txt, lbl)) = copy_payload {
        copy_text_to_clipboard(state, &txt, &lbl);
    }
    if let Some(id) = delete_id {
        state.measure_segments.retain(|s| s.id != id);
        if state.selected_measure_id == Some(id) {
            state.selected_measure_id = None;
        }
    }
}
