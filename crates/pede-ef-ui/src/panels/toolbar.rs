use crate::icons::{icon_button, tool_button, IconKind};
use crate::layout::ToolbarEdge;
use crate::state::{ActiveTool, AppState, SelectMode};
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_plugin_api::PanelId;
use pede_ef_render::ShapeKind;

pub fn show_toolbar(ui: &mut egui::Ui, state: &mut AppState, is_popout: bool) {
    let avail = ui.available_size();
    let is_vertical = avail.y > avail.x * 1.4 && avail.x < 180.0;
    let bg = to_color32(&state.theme.active.colors.toolbar_bg);

    egui::Frame::NONE.fill(bg).inner_margin(4.0).show(ui, |ui| {
        if is_vertical {
            ui.vertical(|ui| {
                render_tool_buttons(ui, state, true, is_popout);
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                render_tool_buttons(ui, state, false, is_popout);
            });
        }
    });
}

fn tool_icon_and_meta(tool: ActiveTool) -> (IconKind, &'static str, &'static str) {
    match tool {
        ActiveTool::Select => (
            IconKind::Select,
            "Select",
            "Select, box/lasso, resize, rotate, or drag objects (V)",
        ),
        ActiveTool::Pan => (IconKind::Pan, "Pan", "Pan document view (H / Middle Mouse)"),
        ActiveTool::EditText => (
            IconKind::EditText,
            "Edit Text",
            "Click any visible PDF text to edit in its original font (T)",
        ),
        ActiveTool::AddTextBox => (
            IconKind::TextBox,
            "Text Box",
            "Click page to insert a styled text box (B)",
        ),
        ActiveTool::AddShape => (
            IconKind::ShapeRect,
            "Shape",
            "Drag or click on page to insert a colored vector shape (R)",
        ),
        ActiveTool::PlaceImage => (
            IconKind::AddImage,
            "Add Image",
            "Select or place an image on the page (I)",
        ),
        ActiveTool::EditLink => (
            IconKind::AddLink,
            "Add Link",
            "Inspect or place embedded hyperlinks (K)",
        ),
        ActiveTool::Sign => (
            IconKind::Sign,
            "Signature",
            "Place drawn or typed signature on page (S)",
        ),
        ActiveTool::SelectVector => (
            IconKind::VectorSvg,
            "Vector SVG",
            "Select vector paths to copy, recolor, or export as SVG",
        ),
    }
}

fn render_tool_buttons(ui: &mut egui::Ui, state: &mut AppState, vertical: bool, is_popout: bool) {
    let accent = to_color32(&state.theme.active.colors.accent);

    // 1. Navigate & Selection Mode
    for tool in [ActiveTool::Select, ActiveTool::Pan] {
        let (icon, label, tip) = tool_icon_and_meta(tool);
        let selected = state.active_tool == tool;
        let resp = if vertical {
            icon_button(ui, icon, 26.0, selected, accent, tip)
        } else {
            tool_button(ui, icon, label, selected, accent, tip)
        };
        if resp.clicked() {
            state.active_tool = tool;
        }
    }
    if state.active_tool == ActiveTool::Select {
        if icon_button(
            ui,
            IconKind::BoxSelect,
            24.0,
            state.select_mode == SelectMode::Box,
            accent,
            "Box / Marquee Select Mode",
        )
        .clicked()
        {
            state.select_mode = SelectMode::Box;
        }
        if icon_button(
            ui,
            IconKind::Lasso,
            24.0,
            state.select_mode == SelectMode::Lasso,
            accent,
            "Freeform Lasso Select Mode",
        )
        .clicked()
        {
            state.select_mode = SelectMode::Lasso;
        }
    }

    ui.separator();

    // 2. Text & Vector Shapes
    for tool in [ActiveTool::EditText, ActiveTool::AddTextBox, ActiveTool::AddShape] {
        let (icon, label, tip) = tool_icon_and_meta(tool);
        let selected = state.active_tool == tool;
        let resp = if vertical {
            icon_button(ui, icon, 26.0, selected, accent, tip)
        } else {
            tool_button(ui, icon, label, selected, accent, tip)
        };
        if resp.clicked() {
            state.active_tool = tool;
        }
    }
    if state.active_tool == ActiveTool::AddShape {
        for (kind, ic, tip) in [
            (ShapeKind::Rect, IconKind::ShapeRect, "Rectangle"),
            (ShapeKind::Ellipse, IconKind::ShapeEllipse, "Ellipse"),
            (ShapeKind::Line, IconKind::ShapeLine, "Line"),
            (ShapeKind::Arrow, IconKind::PopOut, "Arrow"),
        ] {
            if icon_button(ui, ic, 22.0, state.active_shape_kind == kind, accent, tip).clicked() {
                state.active_shape_kind = kind;
            }
        }
    }

    ui.separator();

    // 3. Insert & Extract
    for tool in [
        ActiveTool::PlaceImage,
        ActiveTool::EditLink,
        ActiveTool::Sign,
        ActiveTool::SelectVector,
    ] {
        let (icon, label, tip) = tool_icon_and_meta(tool);
        let selected = state.active_tool == tool;
        let resp = if vertical {
            icon_button(ui, icon, 26.0, selected, accent, tip)
        } else {
            tool_button(ui, icon, label, selected, accent, tip)
        };
        if resp.clicked() {
            state.active_tool = tool;
            if tool == ActiveTool::PlaceImage && state.pending_image_bytes.is_none() {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file()
                {
                    if let Ok(bytes) = std::fs::read(&p) {
                        state.pending_image_bytes = Some(bytes);
                        state.log(format!("Loaded image for placement: {}", p.display()));
                    }
                }
            }
        }
    }

    ui.separator();

    // 4. View / Zoom
    let zcfg = state.theme.active.zoom.clone();
    if icon_button(ui, IconKind::ZoomOut, 24.0, false, accent, "Zoom Out (Ctrl+Scroll)").clicked() {
        state.zoom = (state.zoom / zcfg.step_factor).clamp(zcfg.min_zoom, zcfg.max_zoom);
    }
    let mut pct = state.zoom * 100.0;
    if ui
        .add(
            egui::DragValue::new(&mut pct)
                .speed(2.0)
                .range((zcfg.min_zoom * 100.0)..=(zcfg.max_zoom * 100.0))
                .suffix("%"),
        )
        .changed()
    {
        state.zoom = (pct / 100.0).clamp(zcfg.min_zoom, zcfg.max_zoom);
    }
    if icon_button(ui, IconKind::ZoomIn, 24.0, false, accent, "Zoom In (Ctrl+Scroll)").clicked() {
        state.zoom = (state.zoom * zcfg.step_factor).clamp(zcfg.min_zoom, zcfg.max_zoom);
    }
    if icon_button(ui, IconKind::FitPage, 24.0, false, accent, "Reset Zoom (100%) & Center").clicked() {
        state.zoom = 1.0;
        state.pan_offset = egui::Vec2::ZERO;
    }

    ui.separator();

    // 5. History, Clipboard, Print
    if ui
        .add_enabled_ui(state.history.can_undo(), |ui| {
            icon_button(ui, IconKind::Undo, 24.0, false, accent, "Undo (Ctrl+Z)")
        })
        .inner
        .clicked()
    {
        state.undo();
    }
    if ui
        .add_enabled_ui(state.history.can_redo(), |ui| {
            icon_button(ui, IconKind::Redo, 24.0, false, accent, "Redo (Ctrl+Y)")
        })
        .inner
        .clicked()
    {
        state.redo();
    }
    if icon_button(
        ui,
        IconKind::History,
        24.0,
        state.layout.is_visible(PanelId::History),
        accent,
        "Show Edit History panel",
    )
    .clicked()
    {
        state.focus_panel(PanelId::History);
    }
    if icon_button(
        ui,
        IconKind::Clipboard,
        24.0,
        state.layout.is_visible(PanelId::Clipboard),
        accent,
        "Show Reusable Clipboard panel",
    )
    .clicked()
    {
        state.focus_panel(PanelId::Clipboard);
    }
    if ui
        .add_enabled_ui(state.handle.is_some(), |ui| {
            icon_button(ui, IconKind::Print, 24.0, false, accent, "Print & Margin Preview (Ctrl+P)")
        })
        .inner
        .clicked()
    {
        state.print_state.refresh_printers();
        state.show_print_modal = true;
    }
    if ui
        .add_enabled_ui(state.handle.is_some(), |ui| {
            icon_button(
                ui,
                IconKind::Watermark,
                24.0,
                state.show_watermark_modal,
                accent,
                "Add Customizable Text/Image Watermark",
            )
        })
        .inner
        .clicked()
    {
        state.show_watermark_modal = true;
    }
    if ui
        .add_enabled_ui(state.handle.is_some() && !state.ocr_in_progress, |ui| {
            icon_button(
                ui,
                IconKind::Ocr,
                24.0,
                state.ocr_in_progress,
                accent,
                "OCR Scan & Arrange Text on Current Page",
            )
        })
        .inner
        .clicked()
    {
        state.start_ocr_scan(vec![state.active_page], None);
    }
    if icon_button(
        ui,
        IconKind::Layers,
        24.0,
        state.layout.is_visible(PanelId::Layers),
        accent,
        "Show Layers & Object Z-Order panel",
    )
    .clicked()
    {
        state.focus_panel(PanelId::Layers);
    }
    if icon_button(
        ui,
        IconKind::Mcp,
        24.0,
        state.layout.is_visible(PanelId::Mcp),
        accent,
        "Show MCP Server Setup & Guide",
    )
    .clicked()
    {
        state.focus_panel(PanelId::Mcp);
    }

    if !vertical && !is_popout {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(
                ui,
                IconKind::PopOut,
                24.0,
                false,
                accent,
                "Pop toolbar out into floating OS window",
            )
            .clicked()
            {
                state.layout.pop_out(PanelId::Toolbar);
            }
            ui.menu_button("Dock", |ui| {
                if ui.button("Top").clicked() {
                    state.layout.dock_toolbar_to_edge(ToolbarEdge::Top);
                    ui.close();
                }
                if ui.button("Bottom").clicked() {
                    state.layout.dock_toolbar_to_edge(ToolbarEdge::Bottom);
                    ui.close();
                }
                if ui.button("Left").clicked() {
                    state.layout.dock_toolbar_to_edge(ToolbarEdge::Left);
                    ui.close();
                }
                if ui.button("Right").clicked() {
                    state.layout.dock_toolbar_to_edge(ToolbarEdge::Right);
                    ui.close();
                }
            });
        });
    }
}
