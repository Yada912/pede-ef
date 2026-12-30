use crate::app::open_add_link_for_selection;
use crate::icons::{icon_button, small_icon_button, tool_button, IconKind};
use crate::layout::ToolbarEdge;
use crate::state::{ActiveTool, AppState, SelectMode};
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_core::ops::svg::{add_svg_to_page, SvgPlacement};
use pede_ef_plugin_api::PanelId;
use pede_ef_render::ShapeKind;

fn shape_icon(kind: ShapeKind) -> IconKind {
    match kind {
        ShapeKind::Rect => IconKind::ShapeRect,
        ShapeKind::RoundedRect => IconKind::ShapeRoundedRect,
        ShapeKind::Ellipse => IconKind::ShapeEllipse,
        ShapeKind::Triangle => IconKind::ShapeTriangle,
        ShapeKind::Diamond => IconKind::ShapeDiamond,
        ShapeKind::Pentagon => IconKind::ShapePentagon,
        ShapeKind::Hexagon => IconKind::ShapeHexagon,
        ShapeKind::Star => IconKind::ShapeStar,
        ShapeKind::Line => IconKind::ShapeLine,
        ShapeKind::Arrow => IconKind::ShapeArrow,
        ShapeKind::DoubleArrow => IconKind::ShapeDoubleArrow,
    }
}

/// Greedily packs group indices into rows so no row exceeds `max_row_w`
/// (always placing at least one group per row).
pub fn pack_toolbar_rows(widths: &[f32], max_row_w: f32, gap_x: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut cur_row: Vec<usize> = Vec::new();
    let mut cur_w = 0.0_f32;
    let limit = max_row_w.max(1.0);
    let gap = gap_x.max(0.0);

    for (idx, &w) in widths.iter().enumerate() {
        let item_w = w.max(0.0);
        if cur_row.is_empty() {
            cur_row.push(idx);
            cur_w = item_w;
        } else if cur_w + gap + item_w <= limit {
            cur_row.push(idx);
            cur_w += gap + item_w;
        } else {
            rows.push(cur_row);
            cur_row = vec![idx];
            cur_w = item_w;
        }
    }
    if !cur_row.is_empty() {
        rows.push(cur_row);
    }
    rows
}

fn render_group_box(
    ui: &mut egui::Ui,
    state: &mut AppState,
    title: &str,
    border: egui::Color32,
    inner_max_w: f32,
    add_contents: impl FnOnce(&mut egui::Ui, &mut AppState),
) -> f32 {
    let frame = egui::Frame::NONE
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(5, 3));
    let resp = frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_max_width(inner_max_w.max(48.0));
            ui.label(egui::RichText::new(title).size(9.5).weak());
            ui.horizontal_wrapped(|ui| {
                add_contents(ui, state);
            });
        });
    });
    resp.response.rect.width()
}

pub fn show_toolbar(ui: &mut egui::Ui, state: &mut AppState, is_popout: bool) {
    let clip = ui.clip_rect();
    let avail_w = ui.available_width().max(64.0);
    let is_vertical = clip.width() < 190.0 && clip.height() > clip.width() * 1.2;
    let bg = to_color32(&state.theme.active.colors.toolbar_bg);

    egui::Frame::NONE.fill(bg).inner_margin(4.0).show(ui, |ui| {
        render_tool_buttons(ui, state, is_vertical, is_popout, avail_w);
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
        ActiveTool::Measure => (
            IconKind::Ruler,
            "Measure",
            "Measure point-to-point distance in mm/cm/in/pt and px (M)",
        ),
        ActiveTool::BoxOcr => (
            IconKind::BoxOcr,
            "Box OCR",
            "Drag a box to recognize text non-destructively, then box-select or click words to copy",
        ),
        ActiveTool::BoxCodeScan => (
            IconKind::BoxScan,
            "QR / Barcode",
            "Drag a box on the canvas to scan any QR code or barcode into the QR & Barcodes panel",
        ),
        ActiveTool::BoxTableExtract => (
            IconKind::Table,
            "Table Extract",
            "Drag a box around a table on the canvas to extract it into Tables & Sheets",
        ),
        ActiveTool::BoxFormulaExtract => (
            IconKind::Formula,
            "Formula",
            "Drag a box around a math formula to extract and edit it in Formulas",
        ),
    }
}

struct ToolGroupDef<'a> {
    title: &'a str,
    default_w: f32,
    render: Box<dyn FnOnce(&mut egui::Ui, &mut AppState) + 'a>,
}

fn render_tool_buttons(
    ui: &mut egui::Ui,
    state: &mut AppState,
    vertical: bool,
    is_popout: bool,
    avail_w: f32,
) {
    let accent = to_color32(&state.theme.active.colors.accent);
    let border = to_color32(&state.theme.active.colors.border);

    let mut groups: Vec<ToolGroupDef<'_>> = vec![
        ToolGroupDef {
            title: "Select",
            default_w: 220.0,
            render: Box::new(move |ui, state| render_select_group(ui, state, vertical, accent)),
        },
        ToolGroupDef {
            title: "Edit",
            default_w: 280.0,
            render: Box::new(move |ui, state| render_edit_group(ui, state, vertical, accent)),
        },
        ToolGroupDef {
            title: "Shapes",
            default_w: if state.show_shapes_tray || state.active_tool == ActiveTool::AddShape {
                440.0
            } else {
                130.0
            },
            render: Box::new(move |ui, state| render_shapes_group(ui, state, vertical, accent)),
        },
        ToolGroupDef {
            title: "Insert",
            default_w: 410.0,
            render: Box::new(move |ui, state| render_insert_group(ui, state, vertical, accent)),
        },
        ToolGroupDef {
            title: "Scan & Find",
            default_w: 440.0,
            render: Box::new(move |ui, state| render_scan_find_group(ui, state, vertical, accent)),
        },
        ToolGroupDef {
            title: "View & Actions",
            default_w: 430.0,
            render: Box::new(move |ui, state| render_view_actions_group(ui, state, vertical, accent)),
        },
    ];

    if !is_popout {
        groups.push(ToolGroupDef {
            title: "Dock",
            default_w: 96.0,
            render: Box::new(move |ui, state| render_dock_group(ui, state, accent)),
        });
    }

    if vertical {
        let inner_max_w = (avail_w - 22.0).max(52.0);
        ui.vertical(|ui| {
            for g in groups {
                let measured = render_group_box(ui, state, g.title, border, inner_max_w, g.render);
                let id = egui::Id::unique(("pede_ef_tb_w", g.title));
                ui.ctx().data_mut(|d| d.insert_temp(id, measured));
            }
        });
        return;
    }

    let max_row_w = (avail_w - 14.0).max(120.0);
    let inner_max_w = (max_row_w - 14.0).max(80.0);
    let gap_x = ui.spacing().item_spacing.x;

    let cached_widths: Vec<(f32, bool)> = groups
        .iter()
        .map(|g| {
            let id = egui::Id::unique(("pede_ef_tb_w", g.title));
            match ui.ctx().data(|d| d.get_temp::<f32>(id)) {
                Some(w) => (w, true),
                None => (g.default_w, false),
            }
        })
        .collect();
    let widths: Vec<f32> = cached_widths.iter().map(|&(w, _)| w).collect();
    let rows = pack_toolbar_rows(&widths, max_row_w, gap_x);

    let mut group_slots: Vec<Option<ToolGroupDef<'_>>> = groups.into_iter().map(Some).collect();
    let mut needs_relayout = false;

    ui.vertical(|ui| {
        for row in rows {
            ui.horizontal(|ui| {
                for idx in row {
                    if let Some(g) = group_slots[idx].take() {
                        let (prev_w, had_cache) = cached_widths[idx];
                        let measured =
                            render_group_box(ui, state, g.title, border, inner_max_w, g.render);
                        let id = egui::Id::unique(("pede_ef_tb_w", g.title));
                        ui.ctx().data_mut(|d| d.insert_temp(id, measured));
                        if !had_cache || (measured - prev_w).abs() > 1.5 {
                            needs_relayout = true;
                        }
                    }
                }
            });
        }
    });

    if needs_relayout {
        ui.ctx().request_repaint();
    }
}

fn render_select_group(ui: &mut egui::Ui, state: &mut AppState, vertical: bool, accent: egui::Color32) {
    for tool in [ActiveTool::Select, ActiveTool::Pan] {
        let (icon, label, tip) = tool_icon_and_meta(tool);
        let selected = state.active_tool == tool;
        let resp = if vertical {
            icon_button(ui, icon, 24.0, selected, accent, tip)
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
            22.0,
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
            22.0,
            state.select_mode == SelectMode::Lasso,
            accent,
            "Freeform Lasso Select Mode",
        )
        .clicked()
        {
            state.select_mode = SelectMode::Lasso;
        }
    }
}

fn render_edit_group(ui: &mut egui::Ui, state: &mut AppState, vertical: bool, accent: egui::Color32) {
    for tool in [
        ActiveTool::EditText,
        ActiveTool::AddTextBox,
        ActiveTool::SelectVector,
    ] {
        let (icon, label, tip) = tool_icon_and_meta(tool);
        let selected = state.active_tool == tool;
        let resp = if vertical {
            icon_button(ui, icon, 24.0, selected, accent, tip)
        } else {
            tool_button(ui, icon, label, selected, accent, tip)
        };
        if resp.clicked() {
            state.active_tool = tool;
        }
    }
}

fn render_shapes_group(ui: &mut egui::Ui, state: &mut AppState, vertical: bool, accent: egui::Color32) {
    let active_ic = shape_icon(state.active_shape_kind);
    let selected = state.active_tool == ActiveTool::AddShape;
    let tip = "Drag or click on page to insert selected vector shape (R)";
    let resp = if vertical {
        icon_button(ui, active_ic, 24.0, selected, accent, tip)
    } else {
        tool_button(
            ui,
            active_ic,
            state.active_shape_kind.label(),
            selected,
            accent,
            tip,
        )
    };
    if resp.clicked() {
        state.active_tool = ActiveTool::AddShape;
        state.show_shapes_tray = true;
    }
    let tray_ic = if state.show_shapes_tray {
        IconKind::ArrowUp
    } else {
        IconKind::ArrowDown
    };
    if small_icon_button(
        ui,
        tray_ic,
        "",
        state.show_shapes_tray,
        accent,
        "Expand or collapse Shapes & style palette",
    )
    .clicked()
    {
        state.show_shapes_tray = !state.show_shapes_tray;
    }
    if state.show_shapes_tray || state.active_tool == ActiveTool::AddShape {
        for &kind in ShapeKind::all() {
            if icon_button(
                ui,
                shape_icon(kind),
                22.0,
                state.active_shape_kind == kind && state.active_tool == ActiveTool::AddShape,
                accent,
                kind.label(),
            )
            .clicked()
            {
                state.active_shape_kind = kind;
                state.active_tool = ActiveTool::AddShape;
            }
        }
        ui.checkbox(&mut state.shape_fill_enabled, "Fill");
        if state.shape_fill_enabled {
            let mut rgb = [
                state.shape_fill_rgba[0],
                state.shape_fill_rgba[1],
                state.shape_fill_rgba[2],
            ];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                state.shape_fill_rgba = [rgb[0], rgb[1], rgb[2], 255];
            }
        }
        ui.checkbox(&mut state.shape_stroke_enabled, "Stroke");
        if state.shape_stroke_enabled {
            let mut srgb = [
                state.shape_stroke_rgba[0],
                state.shape_stroke_rgba[1],
                state.shape_stroke_rgba[2],
            ];
            if ui.color_edit_button_srgb(&mut srgb).changed() {
                state.shape_stroke_rgba = [srgb[0], srgb[1], srgb[2], 255];
            }
            ui.add(
                egui::DragValue::new(&mut state.shape_stroke_width)
                    .speed(0.1)
                    .range(0.5..=24.0)
                    .suffix("pt"),
            );
        }
        if state.active_shape_kind == ShapeKind::RoundedRect {
            ui.label("Radius:");
            ui.add(
                egui::DragValue::new(&mut state.shape_corner_radius)
                    .speed(0.25)
                    .range(0.0..=64.0)
                    .suffix("pt"),
            );
        }
    }
}

fn render_insert_group(ui: &mut egui::Ui, state: &mut AppState, vertical: bool, accent: egui::Color32) {
    let has_doc = state.handle.is_some();
    let has_selection = !state.active_selected_indices().is_empty();

    for tool in [ActiveTool::PlaceImage, ActiveTool::Sign] {
        let (icon, label, tip) = tool_icon_and_meta(tool);
        let selected = state.active_tool == tool;
        let resp = if vertical {
            icon_button(ui, icon, 24.0, selected, accent, tip)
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

    let svg_resp = ui
        .add_enabled_ui(has_doc, |ui| {
            if vertical {
                icon_button(
                    ui,
                    IconKind::SvgImport,
                    24.0,
                    false,
                    accent,
                    "Import an SVG file as native vector paths onto the page",
                )
            } else {
                tool_button(
                    ui,
                    IconKind::SvgImport,
                    "Import SVG",
                    false,
                    accent,
                    "Import an SVG file as native vector paths onto the page",
                )
            }
        })
        .inner;
    if svg_resp.clicked() {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("SVG Vector", &["svg"])
            .pick_file()
        {
            if let Ok(svg_text) = std::fs::read_to_string(&p) {
                let before = state.snapshot_before_mutation();
                let page = state.active_page;
                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                    match add_svg_to_page(
                        doc,
                        page,
                        &svg_text,
                        SvgPlacement {
                            x_pt: 96.0,
                            y_pt: 420.0,
                            width_pt: None,
                            height_pt: None,
                        },
                    ) {
                        Ok(_) => state.commit_mutation("Imported SVG vector", before),
                        Err(e) => state.log(format!("SVG import failed: {e}")),
                    }
                }
            }
        }
    }

    let link_tip = if has_selection {
        "Embed a clickable hyperlink onto the selected object, text, or SVG"
    } else {
        "Select an object, text, or SVG first to embed a link"
    };
    let link_resp = ui
        .add_enabled_ui(has_doc && has_selection, |ui| {
            if vertical {
                icon_button(
                    ui,
                    IconKind::AddLink,
                    24.0,
                    state.show_add_link_modal,
                    accent,
                    link_tip,
                )
            } else {
                tool_button(
                    ui,
                    IconKind::AddLink,
                    "Add Link",
                    state.show_add_link_modal,
                    accent,
                    link_tip,
                )
            }
        })
        .inner;
    if link_resp.clicked() {
        open_add_link_for_selection(state);
    }

    let wm_resp = ui
        .add_enabled_ui(has_doc, |ui| {
            if vertical {
                icon_button(
                    ui,
                    IconKind::Watermark,
                    24.0,
                    state.show_watermark_modal,
                    accent,
                    "Add Customizable Text/Image Watermark",
                )
            } else {
                tool_button(
                    ui,
                    IconKind::Watermark,
                    "Watermark",
                    state.show_watermark_modal,
                    accent,
                    "Add Customizable Text/Image Watermark",
                )
            }
        })
        .inner;
    if wm_resp.clicked() {
        state.show_watermark_modal = true;
    }
}

fn render_scan_find_group(ui: &mut egui::Ui, state: &mut AppState, vertical: bool, accent: egui::Color32) {
    let has_doc = state.handle.is_some();

    let ocr_resp = ui
        .add_enabled_ui(has_doc && !state.ocr_in_progress, |ui| {
            if vertical {
                icon_button(
                    ui,
                    IconKind::Ocr,
                    24.0,
                    state.ocr_in_progress,
                    accent,
                    "OCR Scan & Arrange Text on Current Page",
                )
            } else {
                tool_button(
                    ui,
                    IconKind::Ocr,
                    if state.ocr_in_progress {
                        "Scanning..."
                    } else {
                        "OCR Scan"
                    },
                    state.ocr_in_progress,
                    accent,
                    "OCR Scan & Arrange Text on Current Page",
                )
            }
        })
        .inner;
    if ocr_resp.clicked() {
        state.start_ocr_scan(vec![state.active_page], None);
    }

    let box_ocr_resp = ui
        .add_enabled_ui(has_doc, |ui| {
            let (b_ic, b_lbl, b_tip) = tool_icon_and_meta(ActiveTool::BoxOcr);
            if vertical {
                icon_button(
                    ui,
                    b_ic,
                    24.0,
                    state.active_tool == ActiveTool::BoxOcr,
                    accent,
                    b_tip,
                )
            } else {
                tool_button(
                    ui,
                    b_ic,
                    b_lbl,
                    state.active_tool == ActiveTool::BoxOcr,
                    accent,
                    b_tip,
                )
            }
        })
        .inner;
    if box_ocr_resp.clicked() {
        state.active_tool = if state.active_tool == ActiveTool::BoxOcr {
            ActiveTool::Select
        } else {
            ActiveTool::BoxOcr
        };
    }

    let qr_resp = ui
        .add_enabled_ui(has_doc, |ui| {
            let is_qr = state.active_tool == ActiveTool::BoxCodeScan;
            if vertical {
                icon_button(
                    ui,
                    IconKind::BoxScan,
                    24.0,
                    is_qr,
                    accent,
                    "Box Scan QR Code / Barcode on the page",
                )
            } else {
                tool_button(
                    ui,
                    IconKind::BoxScan,
                    "QR / Barcode",
                    is_qr,
                    accent,
                    "Drag a box around any QR code or barcode to scan and decode it",
                )
            }
        })
        .inner;
    if qr_resp.clicked() {
        state.active_tool = if state.active_tool == ActiveTool::BoxCodeScan {
            ActiveTool::Select
        } else {
            ActiveTool::BoxCodeScan
        };
    }

    let tbl_resp = ui
        .add_enabled_ui(has_doc, |ui| {
            let is_tbl = state.active_tool == ActiveTool::BoxTableExtract;
            if vertical {
                icon_button(
                    ui,
                    IconKind::Table,
                    24.0,
                    is_tbl,
                    accent,
                    "Box Extract Spreadsheet / Table",
                )
            } else {
                tool_button(
                    ui,
                    IconKind::Table,
                    "Tables",
                    is_tbl,
                    accent,
                    "Drag a box around any table on the page to extract into Tables & Sheets",
                )
            }
        })
        .inner;
    if tbl_resp.clicked() {
        state.active_tool = if state.active_tool == ActiveTool::BoxTableExtract {
            ActiveTool::Select
        } else {
            ActiveTool::BoxTableExtract
        };
    }

    let frm_resp = ui
        .add_enabled_ui(has_doc, |ui| {
            let is_frm = state.active_tool == ActiveTool::BoxFormulaExtract;
            if vertical {
                icon_button(
                    ui,
                    IconKind::Formula,
                    24.0,
                    is_frm,
                    accent,
                    "Box Extract Math Formula",
                )
            } else {
                tool_button(
                    ui,
                    IconKind::Formula,
                    "Formulas",
                    is_frm,
                    accent,
                    "Drag a box around any equation to extract into Formulas",
                )
            }
        })
        .inner;
    if frm_resp.clicked() {
        state.active_tool = if state.active_tool == ActiveTool::BoxFormulaExtract {
            ActiveTool::Select
        } else {
            ActiveTool::BoxFormulaExtract
        };
    }

    let cam_resp = if vertical {
        icon_button(
            ui,
            IconKind::Camera,
            24.0,
            state.is_panel_visible(PanelId::Scanner),
            accent,
            "Webcam PDF Scanner Studio",
        )
    } else {
        tool_button(
            ui,
            IconKind::Camera,
            "Webcam Scan",
            state.is_panel_visible(PanelId::Scanner),
            accent,
            "Scan paper documents via webcam or photos with auto-crop & OCR",
        )
    };
    if cam_resp.clicked() {
        state.focus_panel(PanelId::Scanner);
    }

    let find_resp = if vertical {
        icon_button(
            ui,
            IconKind::Search,
            24.0,
            state.is_panel_visible(PanelId::Find),
            accent,
            "Find & Replace Text, Images, or Vectors (Ctrl+F / Ctrl+H)",
        )
    } else {
        tool_button(
            ui,
            IconKind::Search,
            "Find",
            state.is_panel_visible(PanelId::Find),
            accent,
            "Find & Replace Text, Images, or Vectors (Ctrl+F / Ctrl+H)",
        )
    };
    if find_resp.clicked() {
        state.open_find_panel();
    }

    let (m_ic, m_lbl, m_tip) = tool_icon_and_meta(ActiveTool::Measure);
    let meas_resp = if vertical {
        icon_button(
            ui,
            m_ic,
            24.0,
            state.active_tool == ActiveTool::Measure,
            accent,
            m_tip,
        )
    } else {
        tool_button(
            ui,
            m_ic,
            m_lbl,
            state.active_tool == ActiveTool::Measure,
            accent,
            m_tip,
        )
    };
    if meas_resp.clicked() {
        state.active_tool = ActiveTool::Measure;
        state.measure_anchor_pt = None;
        state.measure_current_pt = None;
    }

    if icon_button(
        ui,
        IconKind::Ruler,
        24.0,
        state.is_panel_visible(PanelId::Measurements),
        accent,
        "Show Measurements & Point Alignment panel",
    )
    .clicked()
    {
        state.focus_panel(PanelId::Measurements);
    }
    if icon_button(
        ui,
        IconKind::Layers,
        24.0,
        state.is_panel_visible(PanelId::Layers),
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
        state.is_panel_visible(PanelId::Mcp),
        accent,
        "Show MCP Server Setup & Guide",
    )
    .clicked()
    {
        state.focus_panel(PanelId::Mcp);
    }
}

fn render_view_actions_group(ui: &mut egui::Ui, state: &mut AppState, vertical: bool, accent: egui::Color32) {
    let has_doc = state.handle.is_some();
    let zcfg = state.theme.active.zoom.clone();
    if icon_button(ui, IconKind::ZoomOut, 22.0, false, accent, "Zoom Out (Ctrl+Scroll)").clicked() {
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
    if icon_button(ui, IconKind::ZoomIn, 22.0, false, accent, "Zoom In (Ctrl+Scroll)").clicked() {
        state.zoom = (state.zoom * zcfg.step_factor).clamp(zcfg.min_zoom, zcfg.max_zoom);
    }
    if icon_button(ui, IconKind::FitPage, 22.0, false, accent, "Reset Zoom (100%) & Center").clicked() {
        state.zoom = 1.0;
        state.pan_offset = egui::Vec2::ZERO;
    }
    if icon_button(
        ui,
        IconKind::RealScale,
        22.0,
        false,
        accent,
        "1:1 Real-Life Physical Scale (1 cm on screen = 1 cm physical)",
    )
    .clicked()
    {
        let rz = state.real_size_zoom(ui.ctx().pixels_per_point());
        state.zoom = rz;
        state.last_zoom_change_time = Some(std::time::Instant::now());
        state.log(format!("Set 1:1 physical scale ({:.1}%)", rz * 100.0));
    }
    ui.separator();
    if ui
        .add_enabled_ui(state.history.can_undo(), |ui| {
            icon_button(ui, IconKind::Undo, 22.0, false, accent, "Undo (Ctrl+Z)")
        })
        .inner
        .clicked()
    {
        state.undo();
    }
    if ui
        .add_enabled_ui(state.history.can_redo(), |ui| {
            icon_button(ui, IconKind::Redo, 22.0, false, accent, "Redo (Ctrl+Y)")
        })
        .inner
        .clicked()
    {
        state.redo();
    }
    if icon_button(
        ui,
        IconKind::History,
        22.0,
        state.is_panel_visible(PanelId::History),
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
        22.0,
        state.is_panel_visible(PanelId::Clipboard),
        accent,
        "Show Reusable Clipboard panel",
    )
    .clicked()
    {
        state.focus_panel(PanelId::Clipboard);
    }
    let combine_resp = if vertical {
        icon_button(
            ui,
            IconKind::Combine,
            24.0,
            state.show_merge_modal,
            accent,
            "Combine / Merge multiple PDFs & images in custom order",
        )
    } else {
        tool_button(
            ui,
            IconKind::Combine,
            "Combine PDF",
            state.show_merge_modal,
            accent,
            "Combine / Merge multiple PDFs & images in custom order",
        )
    };
    if combine_resp.clicked() {
        state.show_merge_modal = true;
    }
    if ui
        .add_enabled_ui(has_doc, |ui| {
            icon_button(ui, IconKind::Print, 22.0, false, accent, "Print & Margin Preview (Ctrl+P)")
        })
        .inner
        .clicked()
    {
        state.print_state.refresh_printers();
        state.show_print_modal = true;
    }
    ui.separator();
    let present_resp = if vertical {
        icon_button(
            ui,
            IconKind::Present,
            24.0,
            false,
            accent,
            "Start Fullscreen Presentation (F5 from Slide 1, Shift+F5 from current slide)",
        )
    } else {
        tool_button(
            ui,
            IconKind::Present,
            "Present",
            false,
            accent,
            "Start Fullscreen Presentation (F5 from Slide 1, Shift+F5 from current slide)",
        )
    };
    if present_resp.clicked() {
        let shift_down = ui.ctx().input(|i| i.modifiers.shift);
        state.start_presentation(shift_down);
    }
    let (fs_ic, fs_tip) = if state.window_fullscreen {
        (IconKind::ExitFullscreen, "Exit Fullscreen (F11)")
    } else {
        (IconKind::Fullscreen, "Toggle Fullscreen (F11)")
    };
    if icon_button(ui, fs_ic, 22.0, state.window_fullscreen, accent, fs_tip).clicked() {
        state.toggle_fullscreen();
    }
}

fn render_dock_group(ui: &mut egui::Ui, state: &mut AppState, accent: egui::Color32) {
    ui.menu_button("Edge", |ui| {
        if ui.button("Top").clicked() {
            state.dock_toolbar_to_edge(ToolbarEdge::Top);
            ui.close();
        }
        if ui.button("Bottom").clicked() {
            state.dock_toolbar_to_edge(ToolbarEdge::Bottom);
            ui.close();
        }
        if ui.button("Left").clicked() {
            state.dock_toolbar_to_edge(ToolbarEdge::Left);
            ui.close();
        }
        if ui.button("Right").clicked() {
            state.dock_toolbar_to_edge(ToolbarEdge::Right);
            ui.close();
        }
    });
    if icon_button(
        ui,
        IconKind::PopOut,
        22.0,
        false,
        accent,
        "Pop toolbar out into floating OS window",
    )
    .clicked()
    {
        state.pop_out_panel(PanelId::Toolbar);
    }
}

#[cfg(test)]
mod tests {
    use super::pack_toolbar_rows;

    #[test]
    fn pack_toolbar_rows_wraps_without_exceeding_width() {
        let widths = [200.0, 260.0, 140.0, 320.0, 180.0];
        let rows = pack_toolbar_rows(&widths, 500.0, 8.0);
        assert_eq!(rows, vec![vec![0, 1], vec![2, 3], vec![4]]);

        // Oversized single group still occupies its own row cleanly
        let narrow = pack_toolbar_rows(&[300.0, 120.0, 100.0], 220.0, 8.0);
        assert_eq!(narrow, vec![vec![0], vec![1], vec![2]]);
    }
}
