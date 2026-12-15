use crate::state::AppState;
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_core::ops::page_dimensions_pt;
use pede_ef_render::HybridRenderer;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintRangeMode {
    All,
    Current,
    Odd,
    Even,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplexMode {
    Simplex,
    AutoLongEdge,
    AutoShortEdge,
    ManualLongEdge,
    ManualShortEdge,
}

impl DuplexMode {
    pub fn is_duplex(self) -> bool {
        self != DuplexMode::Simplex
    }

    pub fn is_manual(self) -> bool {
        matches!(self, DuplexMode::ManualLongEdge | DuplexMode::ManualShortEdge)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NUpOrder {
    LeftToRightTopToBottom,
    TopToBottomLeftToRight,
    RightToLeftTopToBottom,
    BottomToTopLeftToRight,
}

impl NUpOrder {
    pub fn label(self) -> &'static str {
        match self {
            NUpOrder::LeftToRightTopToBottom => "Left to Right, Top to Bottom",
            NUpOrder::TopToBottomLeftToRight => "Top to Bottom, Left to Right",
            NUpOrder::RightToLeftTopToBottom => "Right to Left, Top to Bottom",
            NUpOrder::BottomToTopLeftToRight => "Bottom to Top, Left to Right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackSideRotation {
    Auto,
    Normal0,
    Rotate180,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintPass {
    AllSheets,
    FrontOnly,
    BackOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintPaper {
    A4,
    Letter,
    Legal,
    A3,
    A5,
    Custom,
}

impl PrintPaper {
    pub fn label(self) -> &'static str {
        match self {
            PrintPaper::A4 => "A4 (210 × 297 mm)",
            PrintPaper::Letter => "Letter (215.9 × 279.4 mm)",
            PrintPaper::Legal => "Legal (215.9 × 355.6 mm)",
            PrintPaper::A3 => "A3 (297 × 420 mm)",
            PrintPaper::A5 => "A5 (148 × 210 mm)",
            PrintPaper::Custom => "Custom Size (mm)",
        }
    }

    pub fn size_mm(self, custom_w: f64, custom_h: f64) -> (f64, f64) {
        match self {
            PrintPaper::A4 => (210.0, 297.0),
            PrintPaper::Letter => (215.9, 279.4),
            PrintPaper::Legal => (215.9, 355.6),
            PrintPaper::A3 => (297.0, 420.0),
            PrintPaper::A5 => (148.0, 210.0),
            PrintPaper::Custom => (custom_w.clamp(40.0, 1200.0), custom_h.clamp(40.0, 1800.0)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintOrientation {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintScaleMode {
    FitPrintable,
    Actual100,
    ShrinkOversized,
    CustomPct,
}

#[derive(Debug, Clone)]
pub struct PrinterDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub hw_margin_left_mm: f64,
    pub hw_margin_top_mm: f64,
    pub hw_margin_right_mm: f64,
    pub hw_margin_bottom_mm: f64,
    pub max_dpi: u32,
}

impl Default for PrinterDeviceInfo {
    fn default() -> Self {
        Self {
            name: "Default System Printer".into(),
            is_default: true,
            hw_margin_left_mm: 4.2,
            hw_margin_top_mm: 4.2,
            hw_margin_right_mm: 4.2,
            hw_margin_bottom_mm: 4.2,
            max_dpi: 600,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PrintSettings {
    pub printer_name: String,
    pub copies: u32,
    pub collate: bool,
    pub range_mode: PrintRangeMode,
    pub custom_pages: String,
    pub reverse_order: bool,
    pub duplex: DuplexMode,
    pub nup_cols: u32,
    pub nup_rows: u32,
    pub nup_gap_h_mm: f64,
    pub nup_gap_v_mm: f64,
    pub nup_order: NUpOrder,
    pub draw_cell_borders: bool,
    pub duplex_back_rotation: BackSideRotation,
    pub duplex_mirror_back_columns: bool,
    pub duplex_back_offset_x_mm: f64,
    pub duplex_back_offset_y_mm: f64,
    pub paper: PrintPaper,
    pub custom_w_mm: f64,
    pub custom_h_mm: f64,
    pub orientation: PrintOrientation,
    pub scale_mode: PrintScaleMode,
    pub custom_scale_pct: f64,
    pub fixed_margin_left_mm: f64,
    pub fixed_margin_top_mm: f64,
    pub fixed_margin_right_mm: f64,
    pub fixed_margin_bottom_mm: f64,
    pub dpi: u32,
    pub grayscale: bool,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            printer_name: String::new(),
            copies: 1,
            collate: true,
            range_mode: PrintRangeMode::All,
            custom_pages: String::new(),
            reverse_order: false,
            duplex: DuplexMode::Simplex,
            nup_cols: 1,
            nup_rows: 1,
            nup_gap_h_mm: 4.0,
            nup_gap_v_mm: 4.0,
            nup_order: NUpOrder::LeftToRightTopToBottom,
            draw_cell_borders: false,
            duplex_back_rotation: BackSideRotation::Auto,
            duplex_mirror_back_columns: true,
            duplex_back_offset_x_mm: 0.0,
            duplex_back_offset_y_mm: 0.0,
            paper: PrintPaper::A4,
            custom_w_mm: 210.0,
            custom_h_mm: 297.0,
            orientation: PrintOrientation::Auto,
            scale_mode: PrintScaleMode::FitPrintable,
            custom_scale_pct: 100.0,
            fixed_margin_left_mm: 4.2,
            fixed_margin_top_mm: 4.2,
            fixed_margin_right_mm: 4.2,
            fixed_margin_bottom_mm: 4.2,
            dpi: 300,
            grayscale: false,
        }
    }
}

pub struct PrintDialogState {
    pub printers: Vec<PrinterDeviceInfo>,
    pub settings: PrintSettings,
    pub preview_seq_idx: usize,
    pub preview_cache: HashMap<(u64, usize, bool), egui::TextureHandle>,
    pub last_status: Option<String>,
}

impl Default for PrintDialogState {
    fn default() -> Self {
        Self {
            printers: Vec::new(),
            settings: PrintSettings::default(),
            preview_seq_idx: 0,
            preview_cache: HashMap::new(),
            last_status: None,
        }
    }
}

impl PrintDialogState {
    pub fn refresh_printers(&mut self) {
        let found = enumerate_printers();
        if self.settings.printer_name.is_empty() || !found.iter().any(|p| p.name == self.settings.printer_name) {
            if let Some(def) = found.iter().find(|p| p.is_default).or_else(|| found.first()) {
                self.settings.printer_name = def.name.clone();
                self.settings.fixed_margin_left_mm = def.hw_margin_left_mm;
                self.settings.fixed_margin_top_mm = def.hw_margin_top_mm;
                self.settings.fixed_margin_right_mm = def.hw_margin_right_mm;
                self.settings.fixed_margin_bottom_mm = def.hw_margin_bottom_mm;
            }
        }
        self.printers = found;
    }

    pub fn apply_selected_printer_margins(&mut self) {
        if let Some(dev) = self.printers.iter().find(|p| p.name == self.settings.printer_name) {
            self.settings.fixed_margin_left_mm = dev.hw_margin_left_mm;
            self.settings.fixed_margin_top_mm = dev.hw_margin_top_mm;
            self.settings.fixed_margin_right_mm = dev.hw_margin_right_mm;
            self.settings.fixed_margin_bottom_mm = dev.hw_margin_bottom_mm;
        }
    }
}

/// Resolve the ordered list of 0-based PDF page indices to spool (before copy/collate expansion).
pub fn resolve_print_pages(total_pages: usize, active_page: usize, settings: &PrintSettings) -> Vec<usize> {
    if total_pages == 0 {
        return Vec::new();
    }
    let mut pages = match settings.range_mode {
        PrintRangeMode::All => (0..total_pages).collect(),
        PrintRangeMode::Current => vec![active_page.min(total_pages - 1)],
        PrintRangeMode::Odd => (0..total_pages).filter(|i| i % 2 == 0).collect(), // 1-based odd
        PrintRangeMode::Even => (0..total_pages).filter(|i| i % 2 == 1).collect(), // 1-based even
        PrintRangeMode::Custom => parse_custom_print_pages(&settings.custom_pages, total_pages),
    };
    if settings.reverse_order {
        pages.reverse();
    }
    pages
}

/// Expand page sequence across copies & collate preference.
pub fn expand_copies(pages: &[usize], copies: u32, collate: bool) -> Vec<usize> {
    let copies = copies.max(1);
    let mut out = Vec::with_capacity(pages.len() * copies as usize);
    if collate {
        for _ in 0..copies {
            out.extend_from_slice(pages);
        }
    } else {
        for &p in pages {
            for _ in 0..copies {
                out.push(p);
            }
        }
    }
    out
}

fn parse_custom_print_pages(spec: &str, total: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            if let (Ok(s), Ok(e)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                if s >= 1 && e >= s {
                    for v in s..=e.min(total) {
                        out.push(v - 1);
                    }
                } else if s >= 1 && s > e {
                    for v in (e.max(1)..=s.min(total)).rev() {
                        out.push(v - 1);
                    }
                }
            }
        } else if let Ok(v) = p.parse::<usize>() {
            if v >= 1 && v <= total {
                out.push(v - 1);
            }
        }
    }
    if out.is_empty() {
        (0..total).collect()
    } else {
        out
    }
}

#[derive(Debug, Clone)]
pub struct PrintSheet {
    pub physical_sheet_idx: usize,
    pub is_back_side: bool,
    pub pages: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct CellPlacementMm {
    pub pdf_page_idx: usize,
    pub cell_rect_mm: [f64; 4], // [x, y, w, h] slot within printable region
    pub draw_rect_mm: [f64; 4], // [x, y, w, h] actual PDF draw bounds
    pub rotate_180: bool,
}

#[derive(Debug, Clone)]
pub struct SheetLayoutMm {
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub is_landscape: bool,
    pub printable_rect_mm: [f64; 4],
    pub cells: Vec<CellPlacementMm>,
}

pub fn build_print_sheets(pages: &[usize], settings: &PrintSettings) -> Vec<PrintSheet> {
    let cols = settings.nup_cols.clamp(1, 8) as usize;
    let rows = settings.nup_rows.clamp(1, 8) as usize;
    let per_side = (cols * rows).max(1);
    let mut sheets = Vec::new();
    for (idx, chunk) in pages.chunks(per_side).enumerate() {
        let (physical_sheet_idx, is_back_side) = if settings.duplex.is_duplex() {
            (idx / 2, idx % 2 == 1)
        } else {
            (idx, false)
        };
        sheets.push(PrintSheet {
            physical_sheet_idx,
            is_back_side,
            pages: chunk.to_vec(),
        });
    }
    sheets
}

pub fn filter_sheets_for_pass(sheets: &[PrintSheet], pass: PrintPass) -> Vec<PrintSheet> {
    match pass {
        PrintPass::AllSheets => sheets.to_vec(),
        PrintPass::FrontOnly => sheets.iter().filter(|s| !s.is_back_side).cloned().collect(),
        PrintPass::BackOnly => sheets.iter().filter(|s| s.is_back_side).cloned().collect(),
    }
}

pub fn resolve_sheet_is_landscape(
    first_page_pt: (f64, f64),
    settings: &PrintSettings,
) -> bool {
    let cols = settings.nup_cols.clamp(1, 8) as f64;
    let rows = settings.nup_rows.clamp(1, 8) as f64;
    match settings.orientation {
        PrintOrientation::Auto => (cols * first_page_pt.0) > (rows * first_page_pt.1),
        PrintOrientation::Portrait => false,
        PrintOrientation::Landscape => true,
    }
}

pub fn compute_sheet_layout(
    sheet: &PrintSheet,
    page_dims_pt: &[(f64, f64)],
    settings: &PrintSettings,
) -> SheetLayoutMm {
    let cols = settings.nup_cols.clamp(1, 8) as usize;
    let rows = settings.nup_rows.clamp(1, 8) as usize;
    let first_dim = page_dims_pt.first().copied().unwrap_or((595.28, 841.89));
    let (base_w, base_h) = settings.paper.size_mm(settings.custom_w_mm, settings.custom_h_mm);
    let is_landscape = resolve_sheet_is_landscape(first_dim, settings);

    let (sheet_w_mm, sheet_h_mm) = if is_landscape && base_w < base_h {
        (base_h, base_w)
    } else if !is_landscape && base_w > base_h {
        (base_h, base_w)
    } else {
        (base_w, base_h)
    };

    let ml = settings.fixed_margin_left_mm.clamp(0.0, sheet_w_mm * 0.4);
    let mt = settings.fixed_margin_top_mm.clamp(0.0, sheet_h_mm * 0.4);
    let mr = settings.fixed_margin_right_mm.clamp(0.0, sheet_w_mm * 0.4);
    let mb = settings.fixed_margin_bottom_mm.clamp(0.0, sheet_h_mm * 0.4);
    let print_w = (sheet_w_mm - ml - mr).max(5.0);
    let print_h = (sheet_h_mm - mt - mb).max(5.0);

    let gap_h = if cols > 1 {
        settings.nup_gap_h_mm.clamp(0.0, 80.0)
    } else {
        0.0
    };
    let gap_v = if rows > 1 {
        settings.nup_gap_v_mm.clamp(0.0, 80.0)
    } else {
        0.0
    };

    let max_gap_h = (print_w - cols as f64 * 4.0).max(0.0);
    let eff_gap_h = if cols > 1 {
        gap_h.min(max_gap_h / (cols - 1) as f64)
    } else {
        0.0
    };
    let max_gap_v = (print_h - rows as f64 * 4.0).max(0.0);
    let eff_gap_v = if rows > 1 {
        gap_v.min(max_gap_v / (rows - 1) as f64)
    } else {
        0.0
    };

    let cell_w = ((print_w - eff_gap_h * (cols - 1) as f64) / cols as f64).max(2.0);
    let cell_h = ((print_h - eff_gap_v * (rows - 1) as f64) / rows as f64).max(2.0);

    let rotate_back = if !sheet.is_back_side {
        false
    } else {
        match settings.duplex_back_rotation {
            BackSideRotation::Normal0 => false,
            BackSideRotation::Rotate180 => true,
            BackSideRotation::Auto => matches!(settings.duplex, DuplexMode::ManualShortEdge),
        }
    };

    let (off_x, off_y) = if sheet.is_back_side {
        (
            settings.duplex_back_offset_x_mm.clamp(-25.0, 25.0),
            settings.duplex_back_offset_y_mm.clamp(-25.0, 25.0),
        )
    } else {
        (0.0, 0.0)
    };

    let mut cells = Vec::with_capacity(sheet.pages.len());
    for (slot_idx, &pdf_page_idx) in sheet.pages.iter().enumerate() {
        let (mut col, row) = match settings.nup_order {
            NUpOrder::LeftToRightTopToBottom => (slot_idx % cols, slot_idx / cols),
            NUpOrder::TopToBottomLeftToRight => (slot_idx / rows, slot_idx % rows),
            NUpOrder::RightToLeftTopToBottom => (cols - 1 - (slot_idx % cols), slot_idx / cols),
            NUpOrder::BottomToTopLeftToRight => (slot_idx / rows, rows - 1 - (slot_idx % rows)),
        };
        if sheet.is_back_side && settings.duplex_mirror_back_columns && cols > 1 {
            col = cols - 1 - col;
        }
        let col = col.min(cols - 1);
        let row = row.min(rows - 1);

        let cell_x = ml + col as f64 * (cell_w + eff_gap_h) + off_x;
        let cell_y = mt + row as f64 * (cell_h + eff_gap_v) + off_y;

        let (pw_pt, ph_pt) = page_dims_pt
            .get(slot_idx)
            .copied()
            .unwrap_or(first_dim);
        let pdf_w_mm = pw_pt * (25.4 / 72.0);
        let pdf_h_mm = ph_pt * (25.4 / 72.0);
        let fit_scale = (cell_w / pdf_w_mm.max(1.0)).min(cell_h / pdf_h_mm.max(1.0));
        let scale = match settings.scale_mode {
            PrintScaleMode::Actual100 => 1.0,
            PrintScaleMode::FitPrintable => fit_scale,
            PrintScaleMode::ShrinkOversized => fit_scale.min(1.0),
            PrintScaleMode::CustomPct => (settings.custom_scale_pct / 100.0).clamp(0.1, 4.0),
        };
        let draw_w = pdf_w_mm * scale;
        let draw_h = pdf_h_mm * scale;
        let draw_x = cell_x + (cell_w - draw_w) * 0.5;
        let draw_y = cell_y + (cell_h - draw_h) * 0.5;

        cells.push(CellPlacementMm {
            pdf_page_idx,
            cell_rect_mm: [cell_x, cell_y, cell_w, cell_h],
            draw_rect_mm: [draw_x, draw_y, draw_w, draw_h],
            rotate_180: rotate_back,
        });
    }

    SheetLayoutMm {
        sheet_w_mm,
        sheet_h_mm,
        is_landscape,
        printable_rect_mm: [ml, mt, print_w, print_h],
        cells,
    }
}

pub fn build_print_instructions(settings: &PrintSettings, sheet_count: usize) -> Vec<String> {
    let cols = settings.nup_cols.clamp(1, 8);
    let rows = settings.nup_rows.clamp(1, 8);
    let per_side = cols * rows;
    let mut lines = Vec::new();
    let orient_lbl = match settings.orientation {
        PrintOrientation::Auto => "Auto Orientation",
        PrintOrientation::Portrait => "Portrait",
        PrintOrientation::Landscape => "Landscape",
    };
    if per_side == 1 {
        lines.push(format!(
            "Layout: 1 page per sheet ({orient_lbl}) · {sheet_count} sheet side(s)."
        ));
    } else {
        lines.push(format!(
            "Layout: {cols}×{rows} ({per_side} pages/sheet), Gaps H {:.1}mm / V {:.1}mm · {sheet_count} sheet side(s).",
            settings.nup_gap_h_mm, settings.nup_gap_v_mm
        ));
    }

    match settings.duplex {
        DuplexMode::Simplex => {
            lines.push("1-Sided: Prints every sheet side once in order.".into());
        }
        DuplexMode::AutoLongEdge => {
            lines.push(
                "Auto 2-Sided (Long Edge): Printer flips paper automatically along the long edge (book style). Click Print once."
                    .into(),
            );
        }
        DuplexMode::AutoShortEdge => {
            lines.push(
                "Auto 2-Sided (Short Edge): Printer flips paper automatically along the short edge (calendar/notepad style). Click Print once."
                    .into(),
            );
        }
        DuplexMode::ManualLongEdge => {
            lines.push(
                "Manual 2-Sided (Long Edge): 1) Click 'Step 1: Front'. 2) Keep Sheet 1 on top, turn the printed stack Left-to-Right (book flip), re-insert with top edge first. 3) Click 'Step 2: Back'."
                    .into(),
            );
        }
        DuplexMode::ManualShortEdge => {
            lines.push(
                "Manual 2-Sided (Short Edge): 1) Click 'Step 1: Front'. 2) Keep Sheet 1 on top, flip the printed stack Top-to-Bottom (notepad flip), re-insert. 3) Click 'Step 2: Back'."
                    .into(),
            );
        }
    }

    if settings.duplex.is_duplex() && cols > 1 {
        lines.push(format!(
            "N-Up Duplex Alignment: Back columns mirror is {} ({} · Offset {:+.1}, {:+.1}mm).",
            if settings.duplex_mirror_back_columns { "ON" } else { "OFF" },
            match settings.duplex_back_rotation {
                BackSideRotation::Auto => "Auto Back Angle",
                BackSideRotation::Normal0 => "Back 0° Upright",
                BackSideRotation::Rotate180 => "Back 180° Flipped",
            },
            settings.duplex_back_offset_x_mm,
            settings.duplex_back_offset_y_mm,
        ));
    }
    lines
}

pub fn show_print_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_print_modal {
        return;
    }
    if state.print_state.printers.is_empty() {
        state.print_state.refresh_printers();
    }

    let mut open = state.show_print_modal;
    let total_pages = state.page_count();
    let active_page = state.active_page;
    let accent = to_color32(&state.theme.active.colors.accent);
    let border_col = to_color32(&state.theme.active.colors.border_strong);

    egui::Window::new("Print Setup — N-Up, 2-Sided & Fixed-Margin Cut Preview")
        .open(&mut open)
        .default_width(960.0)
        .default_height(660.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.columns(2, |cols_ui| {
                // LEFT COLUMN: Comprehensive Print Settings
                egui::ScrollArea::vertical()
                    .id_salt("print_settings_scroll")
                    .show(&mut cols_ui[0], |ui| {
                        ui.strong("Printer");
                        let mut do_refresh = false;
                        ui.horizontal(|ui| {
                            let s = &mut state.print_state.settings;
                            egui::ComboBox::from_id_salt("printer_combo")
                                .selected_text(if s.printer_name.is_empty() {
                                    "Select printer..."
                                } else {
                                    &s.printer_name
                                })
                                .width(270.0)
                                .show_ui(ui, |ui| {
                                    for dev in &state.print_state.printers {
                                        let label = if dev.is_default {
                                            format!("{} (Default)", dev.name)
                                        } else {
                                            dev.name.clone()
                                        };
                                        if ui
                                            .selectable_value(&mut s.printer_name, dev.name.clone(), label)
                                            .clicked()
                                        {
                                            s.fixed_margin_left_mm = dev.hw_margin_left_mm;
                                            s.fixed_margin_top_mm = dev.hw_margin_top_mm;
                                            s.fixed_margin_right_mm = dev.hw_margin_right_mm;
                                            s.fixed_margin_bottom_mm = dev.hw_margin_bottom_mm;
                                        }
                                    }
                                });
                            if ui.small_button("Refresh").clicked() {
                                do_refresh = true;
                            }
                        });
                        if do_refresh {
                            state.print_state.refresh_printers();
                        }

                        let s = &mut state.print_state.settings;
                        ui.separator();
                        ui.strong("Copies & Collate");
                        ui.horizontal(|ui| {
                            ui.label("Copies:");
                            ui.add(egui::DragValue::new(&mut s.copies).range(1..=999));
                            ui.checkbox(&mut s.collate, "Collate (1,2,3 | 1,2,3)");
                        });

                        ui.separator();
                        ui.strong("Pages to Print");
                        ui.horizontal_wrapped(|ui| {
                            ui.radio_value(&mut s.range_mode, PrintRangeMode::All, "All");
                            ui.radio_value(&mut s.range_mode, PrintRangeMode::Current, "Current");
                            ui.radio_value(&mut s.range_mode, PrintRangeMode::Odd, "Odd Only");
                            ui.radio_value(&mut s.range_mode, PrintRangeMode::Even, "Even Only");
                            ui.radio_value(&mut s.range_mode, PrintRangeMode::Custom, "Custom");
                        });
                        if s.range_mode == PrintRangeMode::Custom {
                            ui.add(
                                egui::TextEdit::singleline(&mut s.custom_pages)
                                    .hint_text("e.g. 1-3, 5, 8-6"),
                            );
                        }
                        ui.checkbox(&mut s.reverse_order, "Reverse page order");

                        ui.separator();
                        ui.strong("Pages per Sheet (N-Up) & Cell Spacing");
                        ui.horizontal_wrapped(|ui| {
                            for (lbl, c, r) in [
                                ("1-Up", 1, 1),
                                ("2-Up", 2, 1),
                                ("4-Up", 2, 2),
                                ("6-Up", 3, 2),
                                ("9-Up", 3, 3),
                                ("16-Up", 4, 4),
                            ] {
                                let active = s.nup_cols == c && s.nup_rows == r;
                                if ui.selectable_label(active, lbl).clicked() {
                                    s.nup_cols = c;
                                    s.nup_rows = r;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Cols:");
                            ui.add(egui::DragValue::new(&mut s.nup_cols).range(1..=8));
                            ui.label("Rows:");
                            ui.add(egui::DragValue::new(&mut s.nup_rows).range(1..=8));
                            if s.nup_cols * s.nup_rows > 1 {
                                ui.small(format!("({} pages/sheet)", s.nup_cols * s.nup_rows));
                            }
                        });
                        if s.nup_cols > 1 || s.nup_rows > 1 {
                            ui.horizontal(|ui| {
                                ui.label("H Gap:");
                                ui.add(
                                    egui::DragValue::new(&mut s.nup_gap_h_mm)
                                        .speed(0.25)
                                        .range(0.0..=50.0)
                                        .suffix(" mm"),
                                );
                                ui.label("V Gap:");
                                ui.add(
                                    egui::DragValue::new(&mut s.nup_gap_v_mm)
                                        .speed(0.25)
                                        .range(0.0..=50.0)
                                        .suffix(" mm"),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label("Order:");
                                egui::ComboBox::from_id_salt("nup_order_combo")
                                    .selected_text(s.nup_order.label())
                                    .width(205.0)
                                    .show_ui(ui, |ui| {
                                        for ord in [
                                            NUpOrder::LeftToRightTopToBottom,
                                            NUpOrder::TopToBottomLeftToRight,
                                            NUpOrder::RightToLeftTopToBottom,
                                            NUpOrder::BottomToTopLeftToRight,
                                        ] {
                                            ui.selectable_value(&mut s.nup_order, ord, ord.label());
                                        }
                                    });
                            });
                            ui.checkbox(&mut s.draw_cell_borders, "Draw cell borders / cut guides");
                        }

                        ui.separator();
                        ui.strong("Two-Sided (Duplex) Setup");
                        ui.horizontal_wrapped(|ui| {
                            ui.radio_value(&mut s.duplex, DuplexMode::Simplex, "1-Sided");
                            ui.radio_value(&mut s.duplex, DuplexMode::AutoLongEdge, "Auto: Long Edge");
                            ui.radio_value(&mut s.duplex, DuplexMode::AutoShortEdge, "Auto: Short Edge");
                            ui.radio_value(&mut s.duplex, DuplexMode::ManualLongEdge, "Manual: Long Edge");
                            ui.radio_value(&mut s.duplex, DuplexMode::ManualShortEdge, "Manual: Short Edge");
                        });
                        if s.duplex.is_duplex() {
                            ui.horizontal(|ui| {
                                ui.label("Back Angle:");
                                ui.radio_value(&mut s.duplex_back_rotation, BackSideRotation::Auto, "Auto");
                                ui.radio_value(&mut s.duplex_back_rotation, BackSideRotation::Normal0, "0°");
                                ui.radio_value(&mut s.duplex_back_rotation, BackSideRotation::Rotate180, "180°");
                            });
                            if s.nup_cols > 1 {
                                ui.checkbox(
                                    &mut s.duplex_mirror_back_columns,
                                    "Mirror back-side columns (keeps back cells behind front cells)",
                                );
                            }
                            ui.horizontal(|ui| {
                                ui.label("Back Shift X:");
                                ui.add(
                                    egui::DragValue::new(&mut s.duplex_back_offset_x_mm)
                                        .speed(0.2)
                                        .range(-25.0..=25.0)
                                        .suffix(" mm"),
                                );
                                ui.label("Y:");
                                ui.add(
                                    egui::DragValue::new(&mut s.duplex_back_offset_y_mm)
                                        .speed(0.2)
                                        .range(-25.0..=25.0)
                                        .suffix(" mm"),
                                );
                            });
                        }

                        ui.separator();
                        ui.strong("Paper Size & Orientation");
                        egui::ComboBox::from_id_salt("print_paper_combo")
                            .selected_text(s.paper.label())
                            .width(240.0)
                            .show_ui(ui, |ui| {
                                for p in [
                                    PrintPaper::A4,
                                    PrintPaper::Letter,
                                    PrintPaper::Legal,
                                    PrintPaper::A3,
                                    PrintPaper::A5,
                                    PrintPaper::Custom,
                                ] {
                                    ui.selectable_value(&mut s.paper, p, p.label());
                                }
                            });
                        if s.paper == PrintPaper::Custom {
                            ui.horizontal(|ui| {
                                ui.label("W (mm):");
                                ui.add(egui::DragValue::new(&mut s.custom_w_mm).range(40.0..=1200.0));
                                ui.label("H (mm):");
                                ui.add(egui::DragValue::new(&mut s.custom_h_mm).range(40.0..=1800.0));
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.label("Orientation:");
                            ui.radio_value(&mut s.orientation, PrintOrientation::Auto, "Auto");
                            ui.radio_value(&mut s.orientation, PrintOrientation::Portrait, "Portrait");
                            ui.radio_value(&mut s.orientation, PrintOrientation::Landscape, "Landscape");
                        });

                        ui.separator();
                        ui.strong("Scale & Printer Fixed Cut Margins (mm)");
                        ui.horizontal_wrapped(|ui| {
                            ui.radio_value(&mut s.scale_mode, PrintScaleMode::FitPrintable, "Fit Cell");
                            ui.radio_value(&mut s.scale_mode, PrintScaleMode::Actual100, "Actual 100%");
                            ui.radio_value(&mut s.scale_mode, PrintScaleMode::ShrinkOversized, "Shrink Oversized");
                            ui.radio_value(&mut s.scale_mode, PrintScaleMode::CustomPct, "Custom %");
                        });
                        if s.scale_mode == PrintScaleMode::CustomPct {
                            ui.add(
                                egui::Slider::new(&mut s.custom_scale_pct, 10.0..=250.0)
                                    .suffix("%"),
                            );
                        }
                        egui::Grid::new("fixed_margin_grid").num_columns(4).show(ui, |ui| {
                            ui.label("Left:");
                            ui.add(egui::DragValue::new(&mut s.fixed_margin_left_mm).speed(0.2).range(0.0..=50.0).suffix(" mm"));
                            ui.label("Top:");
                            ui.add(egui::DragValue::new(&mut s.fixed_margin_top_mm).speed(0.2).range(0.0..=50.0).suffix(" mm"));
                            ui.end_row();
                            ui.label("Right:");
                            ui.add(egui::DragValue::new(&mut s.fixed_margin_right_mm).speed(0.2).range(0.0..=50.0).suffix(" mm"));
                            ui.label("Bottom:");
                            ui.add(egui::DragValue::new(&mut s.fixed_margin_bottom_mm).speed(0.2).range(0.0..=50.0).suffix(" mm"));
                            ui.end_row();
                        });
                        if ui.small_button("Reset to Hardware Printer Margins").clicked() {
                            state.print_state.apply_selected_printer_margins();
                        }

                        let s = &mut state.print_state.settings;
                        ui.separator();
                        ui.strong("Quality & Color");
                        ui.horizontal(|ui| {
                            ui.label("DPI:");
                            for preset in [150u32, 300, 600] {
                                ui.selectable_value(&mut s.dpi, preset, format!("{preset}"));
                            }
                            ui.add(egui::DragValue::new(&mut s.dpi).range(72..=1200));
                        });
                        ui.checkbox(&mut s.grayscale, "Grayscale / Black & White");
                    });

                // RIGHT COLUMN: N-Up & Duplex Sheet Preview + Clear Instructions + Print Actions
                cols_ui[1].vertical(|ui| {
                    let base_seq = resolve_print_pages(total_pages, active_page, &state.print_state.settings);
                    if base_seq.is_empty() {
                        ui.label("No pages selected or document empty.");
                        return;
                    }
                    let sheets = build_print_sheets(&base_seq, &state.print_state.settings);
                    if sheets.is_empty() {
                        ui.label("No print sheets generated.");
                        return;
                    }
                    if state.print_state.preview_seq_idx >= sheets.len() {
                        state.print_state.preview_seq_idx = sheets.len() - 1;
                    }
                    let sheet = &sheets[state.print_state.preview_seq_idx];

                    let side_tag = if !state.print_state.settings.duplex.is_duplex() {
                        format!("Sheet {}", sheet.physical_sheet_idx + 1)
                    } else if sheet.is_back_side {
                        format!("Paper #{} · BACK", sheet.physical_sheet_idx + 1)
                    } else {
                        format!("Paper #{} · FRONT", sheet.physical_sheet_idx + 1)
                    };
                    let page_list: Vec<String> = sheet.pages.iter().map(|p| format!("{}", p + 1)).collect();

                    ui.horizontal(|ui| {
                        ui.strong("Sheet & Margin Cut Preview");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::icons::icon_button(
                                ui,
                                crate::icons::IconKind::ChevronRight,
                                20.0,
                                false,
                                accent,
                                "Next sheet",
                            )
                            .clicked()
                                && state.print_state.preview_seq_idx + 1 < sheets.len()
                            {
                                state.print_state.preview_seq_idx += 1;
                            }
                            ui.small(format!(
                                "{}/{} ({side_tag} · p.{})",
                                state.print_state.preview_seq_idx + 1,
                                sheets.len(),
                                page_list.join(",")
                            ));
                            if crate::icons::icon_button(
                                ui,
                                crate::icons::IconKind::ChevronLeft,
                                20.0,
                                false,
                                accent,
                                "Previous sheet",
                            )
                            .clicked()
                                && state.print_state.preview_seq_idx > 0
                            {
                                state.print_state.preview_seq_idx -= 1;
                            }
                        });
                    });

                    // Clear Print Guide Banner
                    egui::Frame::NONE
                        .fill(to_color32(&state.theme.active.colors.surface_alt))
                        .stroke(egui::Stroke::new(1.0, border_col))
                        .corner_radius(egui::CornerRadius::same(4))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            for line in build_print_instructions(&state.print_state.settings, sheets.len()) {
                                ui.small(line);
                            }
                        });
                    ui.add_space(4.0);

                    let page_dims_pt: Vec<(f64, f64)> = sheet
                        .pages
                        .iter()
                        .map(|&pi| {
                            state
                                .rendered_page_dimensions
                                .get(&pi)
                                .copied()
                                .or_else(|| {
                                    state
                                        .handle
                                        .as_ref()
                                        .and_then(|h| h.doc())
                                        .and_then(|d| page_dimensions_pt(d, pi).ok())
                                })
                                .unwrap_or((595.28, 841.89))
                        })
                        .collect();
                    let layout = compute_sheet_layout(sheet, &page_dims_pt, &state.print_state.settings);

                    let preview_avail = ui.available_rect_before_wrap();
                    let box_rect = egui::Rect::from_min_max(
                        preview_avail.min,
                        egui::pos2(preview_avail.max.x, (preview_avail.max.y - 68.0).max(preview_avail.min.y + 120.0)),
                    );
                    let _ = ui.allocate_rect(box_rect, egui::Sense::hover());
                    let painter = ui.painter_at(box_rect);
                    painter.rect_filled(box_rect, 4.0, to_color32(&state.theme.active.colors.canvas_bg));

                    let pad = 16.0;
                    let max_w = (box_rect.width() - pad * 2.0).max(40.0);
                    let max_h = (box_rect.height() - pad * 2.0).max(40.0);
                    let px_per_mm = (max_w / layout.sheet_w_mm as f32)
                        .min(max_h / layout.sheet_h_mm as f32);
                    let sheet_size = egui::vec2(
                        layout.sheet_w_mm as f32 * px_per_mm,
                        layout.sheet_h_mm as f32 * px_per_mm,
                    );
                    let sheet_rect = egui::Rect::from_center_size(box_rect.center(), sheet_size);
                    painter.rect_filled(sheet_rect, 0.0, egui::Color32::WHITE);

                    let pr = layout.printable_rect_mm;
                    let printable_screen = egui::Rect::from_min_size(
                        egui::pos2(
                            sheet_rect.min.x + pr[0] as f32 * px_per_mm,
                            sheet_rect.min.y + pr[1] as f32 * px_per_mm,
                        ),
                        egui::vec2(pr[2] as f32 * px_per_mm, pr[3] as f32 * px_per_mm),
                    );

                    // Ensure preview thumbnails & draw each cell inside printable boundary
                    let clip_outer = printable_screen.intersect(sheet_rect);
                    let mut any_cropped = false;
                    for cell in &layout.cells {
                        let cache_key = (
                            state.doc_revision,
                            cell.pdf_page_idx,
                            state.print_state.settings.grayscale,
                        );
                        if !state.print_state.preview_cache.contains_key(&cache_key) {
                            if let Some(bytes) = &state.cached_pdf_bytes {
                                if let Ok(frame) = state.renderer.render_page_at_dpi(
                                    bytes,
                                    cell.pdf_page_idx,
                                    96,
                                    state.print_state.settings.grayscale,
                                ) {
                                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                                        [frame.width as usize, frame.height as usize],
                                        &frame.rgba,
                                    );
                                    let tex = ctx.load_texture(
                                        format!("print_prev_{}_{}_{}", cache_key.0, cache_key.1, cache_key.2),
                                        ci,
                                        egui::TextureOptions::LINEAR,
                                    );
                                    state.print_state.preview_cache.insert(cache_key, tex);
                                }
                            }
                        }

                        let cr = cell.cell_rect_mm;
                        let cell_screen = egui::Rect::from_min_size(
                            egui::pos2(
                                sheet_rect.min.x + cr[0] as f32 * px_per_mm,
                                sheet_rect.min.y + cr[1] as f32 * px_per_mm,
                            ),
                            egui::vec2(cr[2] as f32 * px_per_mm, cr[3] as f32 * px_per_mm),
                        );
                        let dr = cell.draw_rect_mm;
                        let draw_screen = egui::Rect::from_min_size(
                            egui::pos2(
                                sheet_rect.min.x + dr[0] as f32 * px_per_mm,
                                sheet_rect.min.y + dr[1] as f32 * px_per_mm,
                            ),
                            egui::vec2(dr[2] as f32 * px_per_mm, dr[3] as f32 * px_per_mm),
                        );

                        if dr[0] < pr[0] - 0.1
                            || dr[1] < pr[1] - 0.1
                            || dr[0] + dr[2] > pr[0] + pr[2] + 0.1
                            || dr[1] + dr[3] > pr[1] + pr[3] + 0.1
                        {
                            any_cropped = true;
                        }

                        if let Some(tex) = state.print_state.preview_cache.get(&cache_key) {
                            let uv = if cell.rotate_180 {
                                egui::Rect::from_min_max(egui::pos2(1.0, 1.0), egui::pos2(0.0, 0.0))
                            } else {
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
                            };
                            let cell_clip = clip_outer.intersect(cell_screen);
                            if cell_clip.is_positive() {
                                painter.with_clip_rect(cell_clip).image(
                                    tex.id(),
                                    draw_screen,
                                    uv,
                                    egui::Color32::WHITE,
                                );
                            }
                        }

                        if state.print_state.settings.draw_cell_borders || layout.cells.len() > 1 {
                            let border_c = if state.print_state.settings.draw_cell_borders {
                                egui::Color32::from_rgb(71, 85, 105)
                            } else {
                                egui::Color32::from_rgba_unmultiplied(59, 130, 246, 110)
                            };
                            painter.rect_stroke(
                                cell_screen.intersect(sheet_rect),
                                0.0,
                                egui::Stroke::new(0.9, border_c),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if layout.cells.len() > 1 {
                            let badge = format!(
                                "P{}{}",
                                cell.pdf_page_idx + 1,
                                if cell.rotate_180 { " 180deg" } else { "" }
                            );
                            painter.text(
                                cell_screen.left_top() + egui::vec2(4.0, 4.0),
                                egui::Align2::LEFT_TOP,
                                badge,
                                egui::FontId::monospace(9.5),
                                accent,
                            );
                        }
                    }

                    // Highlight outer margin strip in faint red to indicate fixed printer cut area
                    let cut_col = egui::Color32::from_rgba_unmultiplied(220, 38, 38, 42);
                    let top_strip = egui::Rect::from_min_max(
                        sheet_rect.min,
                        egui::pos2(sheet_rect.max.x, printable_screen.min.y),
                    );
                    let bot_strip = egui::Rect::from_min_max(
                        egui::pos2(sheet_rect.min.x, printable_screen.max.y),
                        sheet_rect.max,
                    );
                    let left_strip = egui::Rect::from_min_max(
                        egui::pos2(sheet_rect.min.x, printable_screen.min.y),
                        egui::pos2(printable_screen.min.x, printable_screen.max.y),
                    );
                    let right_strip = egui::Rect::from_min_max(
                        egui::pos2(printable_screen.max.x, printable_screen.min.y),
                        egui::pos2(sheet_rect.max.x, printable_screen.max.y),
                    );
                    for s_rect in [top_strip, bot_strip, left_strip, right_strip] {
                        painter.rect_filled(s_rect, 0.0, cut_col);
                    }

                    painter.rect_stroke(
                        printable_screen,
                        0.0,
                        egui::Stroke::new(1.2, egui::Color32::from_rgb(220, 38, 38)),
                        egui::StrokeKind::Inside,
                    );
                    painter.rect_stroke(
                        sheet_rect,
                        0.0,
                        egui::Stroke::new(1.5, accent),
                        egui::StrokeKind::Outside,
                    );

                    if state.print_state.settings.duplex.is_duplex() {
                        let side_badge = if sheet.is_back_side {
                            "BACK SIDE"
                        } else {
                            "FRONT SIDE"
                        };
                        painter.text(
                            sheet_rect.right_top() + egui::vec2(-6.0, 6.0),
                            egui::Align2::RIGHT_TOP,
                            side_badge,
                            egui::FontId::monospace(10.5),
                            if sheet.is_back_side {
                                egui::Color32::from_rgb(234, 88, 12)
                            } else {
                                egui::Color32::from_rgb(37, 99, 235)
                            },
                        );
                    }

                    ui.add_space(4.0);
                    ui.small(format!(
                        "Paper {:.1}×{:.1}mm ({}) | Printable {:.1}×{:.1}mm{}",
                        layout.sheet_w_mm,
                        layout.sheet_h_mm,
                        if layout.is_landscape { "Landscape" } else { "Portrait" },
                        pr[2],
                        pr[3],
                        if any_cropped { " | Red area outside margins will be cut" } else { "" }
                    ));

                    ui.horizontal(|ui| {
                        let copies = state.print_state.settings.copies.max(1) as usize;
                        if state.print_state.settings.duplex.is_manual() {
                            let front_cnt = filter_sheets_for_pass(&sheets, PrintPass::FrontOnly).len() * copies;
                            let back_cnt = filter_sheets_for_pass(&sheets, PrintPass::BackOnly).len() * copies;
                            if ui.button(format!("Step 1: Print Front ({front_cnt})")).clicked() {
                                if let Some(bytes) = state.latest_pdf_bytes() {
                                    match execute_print_job(
                                        &state.renderer,
                                        &bytes,
                                        total_pages,
                                        active_page,
                                        &state.print_state.settings,
                                        PrintPass::FrontOnly,
                                    ) {
                                        Ok(msg) => {
                                            state.print_state.last_status = Some(format!("{msg} — Flip stack, then run Step 2"));
                                            state.log(msg);
                                        }
                                        Err(e) => {
                                            state.print_state.last_status = Some(format!("Print error: {e}"));
                                            state.log(format!("Print failed: {e}"));
                                        }
                                    }
                                }
                            }
                            if ui.button(format!("Step 2: Print Back ({back_cnt})")).clicked() {
                                if let Some(bytes) = state.latest_pdf_bytes() {
                                    match execute_print_job(
                                        &state.renderer,
                                        &bytes,
                                        total_pages,
                                        active_page,
                                        &state.print_state.settings,
                                        PrintPass::BackOnly,
                                    ) {
                                        Ok(msg) => {
                                            state.print_state.last_status = Some(msg.clone());
                                            state.log(msg);
                                            state.show_print_modal = false;
                                        }
                                        Err(e) => {
                                            state.print_state.last_status = Some(format!("Print error: {e}"));
                                            state.log(format!("Print failed: {e}"));
                                        }
                                    }
                                }
                            }
                        } else {
                            let spool_count = sheets.len() * copies;
                            if ui.button(format!("Print ({spool_count} sheet side(s))")).clicked() {
                                if let Some(bytes) = state.latest_pdf_bytes() {
                                    match execute_print_job(
                                        &state.renderer,
                                        &bytes,
                                        total_pages,
                                        active_page,
                                        &state.print_state.settings,
                                        PrintPass::AllSheets,
                                    ) {
                                        Ok(msg) => {
                                            state.print_state.last_status = Some(msg.clone());
                                            state.log(msg);
                                            state.show_print_modal = false;
                                        }
                                        Err(e) => {
                                            state.print_state.last_status = Some(format!("Print error: {e}"));
                                            state.log(format!("Print failed: {e}"));
                                        }
                                    }
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            state.show_print_modal = false;
                        }
                        if let Some(st) = &state.print_state.last_status {
                            ui.small(st);
                        }
                    });
                });
            });
        });

    if !open {
        state.show_print_modal = false;
    }
}

#[cfg(windows)]
mod win_print {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct PrinterInfo4W {
        printer_name: *mut u16,
        server_name: *mut u16,
        attributes: u32,
    }

    #[repr(C)]
    struct DocInfoW {
        cb_size: i32,
        doc_name: *const u16,
        output: *const u16,
        datatype: *const u16,
        fw_type: u32,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    const PRINTER_ENUM_LOCAL: u32 = 0x0000_0002;
    const PRINTER_ENUM_CONNECTIONS: u32 = 0x0000_0004;
    const DM_OUT_BUFFER: u32 = 2;
    const DM_IN_BUFFER: u32 = 8;

    const DM_ORIENTATION: u32 = 0x0000_0001;
    const DM_PAPERSIZE: u32 = 0x0000_0002;
    const DM_PAPERLENGTH: u32 = 0x0000_0004;
    const DM_PAPERWIDTH: u32 = 0x0000_0008;
    const DM_COPIES: u32 = 0x0000_0100;
    const DM_PRINTQUALITY: u32 = 0x0000_0400;
    const DM_COLOR: u32 = 0x0000_0800;
    const DM_DUPLEX: u32 = 0x0000_1000;
    const DM_COLLATE: u32 = 0x0000_8000;

    const HORZRES: i32 = 8;
    const VERTRES: i32 = 10;
    const LOGPIXELSX: i32 = 88;
    const LOGPIXELSY: i32 = 90;
    const PHYSICALWIDTH: i32 = 110;
    const PHYSICALHEIGHT: i32 = 111;
    const PHYSICALOFFSETX: i32 = 112;
    const PHYSICALOFFSETY: i32 = 113;

    #[link(name = "winspool")]
    unsafe extern "system" {
        fn EnumPrintersW(
            flags: u32,
            name: *const u16,
            level: u32,
            p_printer_enum: *mut u8,
            cb_buf: u32,
            pcb_needed: *mut u32,
            pc_returned: *mut u32,
        ) -> i32;
        fn GetDefaultPrinterW(psz_buffer: *mut u16, pcch_buffer: *mut u32) -> i32;
        fn OpenPrinterW(
            p_printer_name: *const u16,
            ph_printer: *mut *mut c_void,
            p_default: *const c_void,
        ) -> i32;
        fn ClosePrinter(h_printer: *mut c_void) -> i32;
        fn DocumentPropertiesW(
            hwnd: *mut c_void,
            h_printer: *mut c_void,
            p_device_name: *const u16,
            p_dev_mode_output: *mut u8,
            p_dev_mode_input: *const u8,
            f_mode: u32,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateDCW(
            pwsz_driver: *const u16,
            pwsz_device: *const u16,
            psz_port: *const u16,
            pdm: *const u8,
        ) -> *mut c_void;
        fn DeleteDC(hdc: *mut c_void) -> i32;
        fn GetDeviceCaps(hdc: *mut c_void, index: i32) -> i32;
        fn StartDocW(hdc: *mut c_void, lpdi: *const DocInfoW) -> i32;
        fn EndDoc(hdc: *mut c_void) -> i32;
        fn StartPage(hdc: *mut c_void) -> i32;
        fn EndPage(hdc: *mut c_void) -> i32;
        fn StretchDIBits(
            hdc: *mut c_void,
            x_dest: i32,
            y_dest: i32,
            dest_width: i32,
            dest_height: i32,
            x_src: i32,
            y_src: i32,
            src_width: i32,
            src_height: i32,
            lp_bits: *const c_void,
            lpbmi: *const BitmapInfoHeader,
            i_usage: u32,
            rop: u32,
        ) -> i32;
        fn SetStretchBltMode(hdc: *mut c_void, mode: i32) -> i32;
        fn MoveToEx(hdc: *mut c_void, x: i32, y: i32, lp_pt: *mut c_void) -> i32;
        fn LineTo(hdc: *mut c_void, x: i32, y: i32) -> i32;
        fn CreatePen(i_style: i32, c_width: i32, color: u32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide_ptr(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while unsafe { *p.add(len) } != 0 {
            len += 1;
        }
        let slice = unsafe { std::slice::from_raw_parts(p, len) };
        String::from_utf16_lossy(slice)
    }

    fn query_hw_margins(printer_name: &str) -> (f64, f64, f64, f64, u32) {
        let driver = to_wide_null("WINSPOOL");
        let dev = to_wide_null(printer_name);
        unsafe {
            let hdc = CreateDCW(driver.as_ptr(), dev.as_ptr(), ptr::null(), ptr::null());
            if hdc.is_null() {
                return (4.2, 4.2, 4.2, 4.2, 600);
            }
            let dpi_x = GetDeviceCaps(hdc, LOGPIXELSX).max(72) as f64;
            let dpi_y = GetDeviceCaps(hdc, LOGPIXELSY).max(72) as f64;
            let phys_w = GetDeviceCaps(hdc, PHYSICALWIDTH).max(1) as f64;
            let phys_h = GetDeviceCaps(hdc, PHYSICALHEIGHT).max(1) as f64;
            let horz = GetDeviceCaps(hdc, HORZRES).max(1) as f64;
            let vert = GetDeviceCaps(hdc, VERTRES).max(1) as f64;
            let off_x = GetDeviceCaps(hdc, PHYSICALOFFSETX).max(0) as f64;
            let off_y = GetDeviceCaps(hdc, PHYSICALOFFSETY).max(0) as f64;
            DeleteDC(hdc);

            let ml = off_x / dpi_x * 25.4;
            let mt = off_y / dpi_y * 25.4;
            let mr = ((phys_w - off_x - horz).max(0.0)) / dpi_x * 25.4;
            let mb = ((phys_h - off_y - vert).max(0.0)) / dpi_y * 25.4;
            (ml, mt, mr, mb, dpi_x.round() as u32)
        }
    }

    pub fn enumerate_printers() -> Vec<PrinterDeviceInfo> {
        let mut def_buf = vec![0u16; 260];
        let mut def_len = def_buf.len() as u32;
        let def_name = unsafe {
            if GetDefaultPrinterW(def_buf.as_mut_ptr(), &mut def_len) != 0 {
                let actual = def_len.saturating_sub(1) as usize;
                String::from_utf16_lossy(&def_buf[..actual.min(def_buf.len())])
            } else {
                String::new()
            }
        };

        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let mut needed = 0u32;
        let mut returned = 0u32;
        unsafe {
            EnumPrintersW(flags, ptr::null(), 4, ptr::null_mut(), 0, &mut needed, &mut returned);
            if needed == 0 {
                return vec![PrinterDeviceInfo::default()];
            }
            let mut buf = vec![0u8; needed as usize];
            if EnumPrintersW(
                flags,
                ptr::null(),
                4,
                buf.as_mut_ptr(),
                needed,
                &mut needed,
                &mut returned,
            ) == 0
            {
                return vec![PrinterDeviceInfo::default()];
            }

            let infos = std::slice::from_raw_parts(
                buf.as_ptr() as *const PrinterInfo4W,
                returned as usize,
            );
            let mut out = Vec::with_capacity(infos.len());
            for info in infos {
                let name = from_wide_ptr(info.printer_name);
                if name.is_empty() {
                    continue;
                }
                let (ml, mt, mr, mb, max_dpi) = query_hw_margins(&name);
                let is_default = !def_name.is_empty() && name.eq_ignore_ascii_case(&def_name);
                out.push(PrinterDeviceInfo {
                    name,
                    is_default,
                    hw_margin_left_mm: ml,
                    hw_margin_top_mm: mt,
                    hw_margin_right_mm: mr,
                    hw_margin_bottom_mm: mb,
                    max_dpi,
                });
            }
            if out.is_empty() {
                out.push(PrinterDeviceInfo::default());
            }
            out
        }
    }

    fn write_u32(buf: &mut [u8], off: usize, v: u32) {
        if off + 4 <= buf.len() {
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    fn read_u32(buf: &[u8], off: usize) -> u32 {
        if off + 4 <= buf.len() {
            u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
        } else {
            0
        }
    }

    fn write_i16(buf: &mut [u8], off: usize, v: i16) {
        if off + 2 <= buf.len() {
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    pub fn execute_print_job(
        renderer: &HybridRenderer,
        pdf_bytes: &[u8],
        total_pages: usize,
        active_page: usize,
        settings: &PrintSettings,
        pass: PrintPass,
    ) -> Result<String, String> {
        let base_pages = resolve_print_pages(total_pages, active_page, settings);
        if base_pages.is_empty() {
            return Err("No pages selected to print".into());
        }
        let spool_pages = expand_copies(&base_pages, settings.copies, settings.collate);
        let all_sheets = build_print_sheets(&spool_pages, settings);
        let sheets = filter_sheets_for_pass(&all_sheets, pass);
        if sheets.is_empty() {
            return Err("No sheets match the selected print pass".into());
        }
        if settings.printer_name.is_empty() {
            return Err("No printer selected".into());
        }

        let loaded_doc = lopdf::Document::load_mem(pdf_bytes).ok();
        let page_dim_fn = |pi: usize| -> (f64, f64) {
            loaded_doc
                .as_ref()
                .and_then(|d| page_dimensions_pt(d, pi).ok())
                .unwrap_or((595.28, 841.89))
        };
        let first_sheet_first_page = sheets[0].pages.first().copied().unwrap_or(0);
        let want_landscape = resolve_sheet_is_landscape(page_dim_fn(first_sheet_first_page), settings);

        let dev_wide = to_wide_null(&settings.printer_name);
        let driver_wide = to_wide_null("WINSPOOL");

        // Configure DEVMODEW for duplex, paper size, copies, collate, and print quality
        let mut devmode_buf: Vec<u8> = Vec::new();
        unsafe {
            let mut h_printer: *mut c_void = ptr::null_mut();
            if OpenPrinterW(dev_wide.as_ptr(), &mut h_printer, ptr::null()) != 0 && !h_printer.is_null() {
                let sz = DocumentPropertiesW(
                    ptr::null_mut(),
                    h_printer,
                    dev_wide.as_ptr(),
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
                if sz > 128 {
                    devmode_buf.resize(sz as usize, 0);
                    if DocumentPropertiesW(
                        ptr::null_mut(),
                        h_printer,
                        dev_wide.as_ptr(),
                        devmode_buf.as_mut_ptr(),
                        ptr::null(),
                        DM_OUT_BUFFER,
                    ) >= 0
                    {
                        let mut fields = read_u32(&devmode_buf, 72);
                        let orient: i16 = if want_landscape { 2 } else { 1 };
                        write_i16(&mut devmode_buf, 76, orient);
                        fields |= DM_ORIENTATION;

                        // Paper size & custom mm
                        let (pw_mm, ph_mm) = settings.paper.size_mm(settings.custom_w_mm, settings.custom_h_mm);
                        let dm_paper: i16 = match settings.paper {
                            PrintPaper::Letter => 1,
                            PrintPaper::Legal => 5,
                            PrintPaper::A3 => 8,
                            PrintPaper::A4 => 9,
                            PrintPaper::A5 => 11,
                            PrintPaper::Custom => 256,
                        };
                        write_i16(&mut devmode_buf, 78, dm_paper);
                        write_i16(&mut devmode_buf, 80, (ph_mm * 10.0).round() as i16);
                        write_i16(&mut devmode_buf, 82, (pw_mm * 10.0).round() as i16);
                        fields |= DM_PAPERSIZE | DM_PAPERLENGTH | DM_PAPERWIDTH;

                        // Keep hardware copies = 1 so N-up & pass grouping remain deterministic
                        write_i16(&mut devmode_buf, 86, 1);
                        fields |= DM_COPIES;

                        write_i16(&mut devmode_buf, 100, if settings.collate { 1 } else { 0 });
                        fields |= DM_COLLATE;

                        // Duplex (manual modes keep driver at simplex for Step 1 / Step 2)
                        let dup: i16 = match settings.duplex {
                            DuplexMode::Simplex
                            | DuplexMode::ManualLongEdge
                            | DuplexMode::ManualShortEdge => 1,
                            DuplexMode::AutoLongEdge => 2,
                            DuplexMode::AutoShortEdge => 3,
                        };
                        write_i16(&mut devmode_buf, 94, dup);
                        fields |= DM_DUPLEX;

                        write_i16(&mut devmode_buf, 92, if settings.grayscale { 1 } else { 2 });
                        fields |= DM_COLOR;
                        write_i16(&mut devmode_buf, 90, settings.dpi.clamp(72, 1200) as i16);
                        fields |= DM_PRINTQUALITY;

                        write_u32(&mut devmode_buf, 72, fields);
                        let _ = DocumentPropertiesW(
                            ptr::null_mut(),
                            h_printer,
                            dev_wide.as_ptr(),
                            devmode_buf.as_mut_ptr(),
                            devmode_buf.as_ptr(),
                            DM_IN_BUFFER | DM_OUT_BUFFER,
                        );
                    } else {
                        devmode_buf.clear();
                    }
                }
                ClosePrinter(h_printer);
            }
        }

        let dm_ptr = if devmode_buf.is_empty() {
            ptr::null()
        } else {
            devmode_buf.as_ptr()
        };

        let hdc = unsafe { CreateDCW(driver_wide.as_ptr(), dev_wide.as_ptr(), ptr::null(), dm_ptr) };
        if hdc.is_null() {
            return Err(format!("Failed to open printer DC for '{}'", settings.printer_name));
        }

        let doc_name = to_wide_null("pede-ef - pdf editor Print Job");
        let di = DocInfoW {
            cb_size: std::mem::size_of::<DocInfoW>() as i32,
            doc_name: doc_name.as_ptr(),
            output: ptr::null(),
            datatype: ptr::null(),
            fw_type: 0,
        };

        let started = unsafe { StartDocW(hdc, &di) };
        if started <= 0 {
            unsafe { DeleteDC(hdc) };
            return Err("StartDocW failed".into());
        }

        let dev_dpi_x = unsafe { GetDeviceCaps(hdc, LOGPIXELSX).max(72) as f64 };
        let dev_dpi_y = unsafe { GetDeviceCaps(hdc, LOGPIXELSY).max(72) as f64 };
        let off_x_px = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETX).max(0) as f64 };
        let off_y_px = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETY).max(0) as f64 };
        let horz_px = unsafe { GetDeviceCaps(hdc, HORZRES).max(1) as f64 };
        let vert_px = unsafe { GetDeviceCaps(hdc, VERTRES).max(1) as f64 };
        let _ = (horz_px, vert_px);

        unsafe { SetStretchBltMode(hdc, 4) }; // HALFTONE

        let border_pen = if settings.draw_cell_borders {
            unsafe { CreatePen(0, 1, 0x0064_748B) }
        } else {
            ptr::null_mut()
        };

        // Cache rasterized page DIBs (normal + 180-rotated) across sheets & copies
        let mut frame_cache: HashMap<(usize, bool), (u32, u32, Vec<u8>)> = HashMap::new();
        let mut printed_count = 0usize;

        for sheet in &sheets {
            let page_dims: Vec<(f64, f64)> = sheet.pages.iter().map(|&pi| page_dim_fn(pi)).collect();
            let layout = compute_sheet_layout(sheet, &page_dims, settings);

            unsafe {
                if StartPage(hdc) <= 0 {
                    continue;
                }
            }

            for cell in &layout.cells {
                let key = (cell.pdf_page_idx, cell.rotate_180);
                if !frame_cache.contains_key(&key) {
                    let frame = renderer
                        .render_page_at_dpi(pdf_bytes, cell.pdf_page_idx, settings.dpi, settings.grayscale)
                        .map_err(|e| e.to_string())?;
                    let mut bgra = frame.rgba;
                    for px in bgra.chunks_exact_mut(4) {
                        px.swap(0, 2);
                    }
                    if cell.rotate_180 {
                        let px_cnt = bgra.len() / 4;
                        for i in 0..(px_cnt / 2) {
                            let j = px_cnt - 1 - i;
                            for c in 0..4 {
                                bgra.swap(i * 4 + c, j * 4 + c);
                            }
                        }
                    }
                    frame_cache.insert(key, (frame.width, frame.height, bgra));
                }

                let (fw, fh, bgra) = &frame_cache[&key];
                let bmi = BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: *fw as i32,
                    bi_height: -(*fh as i32),
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0, // BI_RGB
                    bi_size_image: bgra.len() as u32,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                };

                let dr = cell.draw_rect_mm;
                let dest_x = ((dr[0] / 25.4) * dev_dpi_x - off_x_px).round() as i32;
                let dest_y = ((dr[1] / 25.4) * dev_dpi_y - off_y_px).round() as i32;
                let dest_w = ((dr[2] / 25.4) * dev_dpi_x).round().max(1.0) as i32;
                let dest_h = ((dr[3] / 25.4) * dev_dpi_y).round().max(1.0) as i32;

                unsafe {
                    StretchDIBits(
                        hdc,
                        dest_x,
                        dest_y,
                        dest_w,
                        dest_h,
                        0,
                        0,
                        *fw as i32,
                        *fh as i32,
                        bgra.as_ptr() as *const c_void,
                        &bmi,
                        0,
                        0x00CC_0020,
                    );

                    if !border_pen.is_null() {
                        let old_pen = SelectObject(hdc, border_pen);
                        let cr = cell.cell_rect_mm;
                        let cx0 = ((cr[0] / 25.4) * dev_dpi_x - off_x_px).round() as i32;
                        let cy0 = ((cr[1] / 25.4) * dev_dpi_y - off_y_px).round() as i32;
                        let cx1 = (((cr[0] + cr[2]) / 25.4) * dev_dpi_x - off_x_px).round() as i32;
                        let cy1 = (((cr[1] + cr[3]) / 25.4) * dev_dpi_y - off_y_px).round() as i32;
                        MoveToEx(hdc, cx0, cy0, ptr::null_mut());
                        LineTo(hdc, cx1, cy0);
                        LineTo(hdc, cx1, cy1);
                        LineTo(hdc, cx0, cy1);
                        LineTo(hdc, cx0, cy0);
                        SelectObject(hdc, old_pen);
                    }
                }
            }

            unsafe {
                EndPage(hdc);
            }
            printed_count += 1;
        }

        if !border_pen.is_null() {
            unsafe { DeleteObject(border_pen) };
        }
        unsafe {
            EndDoc(hdc);
            DeleteDC(hdc);
        }

        let pass_lbl = match pass {
            PrintPass::AllSheets => "",
            PrintPass::FrontOnly => " (Front Pass)",
            PrintPass::BackOnly => " (Back Pass)",
        };
        Ok(format!(
            "Spooled {} sheet side(s){} at {} DPI to '{}'",
            printed_count, pass_lbl, settings.dpi, settings.printer_name
        ))
    }
}

pub fn enumerate_printers() -> Vec<PrinterDeviceInfo> {
    #[cfg(windows)]
    {
        win_print::enumerate_printers()
    }
    #[cfg(not(windows))]
    {
        vec![PrinterDeviceInfo::default()]
    }
}

pub fn execute_print_job(
    renderer: &HybridRenderer,
    pdf_bytes: &[u8],
    total_pages: usize,
    active_page: usize,
    settings: &PrintSettings,
    pass: PrintPass,
) -> Result<String, String> {
    #[cfg(windows)]
    {
        win_print::execute_print_job(renderer, pdf_bytes, total_pages, active_page, settings, pass)
    }
    #[cfg(not(windows))]
    {
        let _ = (renderer, pdf_bytes, total_pages, active_page, settings, pass);
        Err("Native GDI printing is only supported on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_page_resolution_and_copies() {
        let mut s = PrintSettings::default();
        assert_eq!(resolve_print_pages(5, 2, &s), vec![0, 1, 2, 3, 4]);

        s.range_mode = PrintRangeMode::Odd;
        assert_eq!(resolve_print_pages(5, 2, &s), vec![0, 2, 4]);

        s.range_mode = PrintRangeMode::Even;
        assert_eq!(resolve_print_pages(5, 2, &s), vec![1, 3]);

        s.range_mode = PrintRangeMode::Custom;
        s.custom_pages = "4,1-2".into();
        s.reverse_order = true;
        assert_eq!(resolve_print_pages(5, 0, &s), vec![1, 0, 3]);

        assert_eq!(expand_copies(&[0, 1], 2, true), vec![0, 1, 0, 1]);
        assert_eq!(expand_copies(&[0, 1], 2, false), vec![0, 0, 1, 1]);
    }

    #[test]
    fn nup_grouping_gaps_and_duplex_mirroring() {
        let mut s = PrintSettings::default();
        s.paper = PrintPaper::A4;
        s.fixed_margin_left_mm = 10.0;
        s.fixed_margin_top_mm = 10.0;
        s.fixed_margin_right_mm = 10.0;
        s.fixed_margin_bottom_mm = 10.0;
        s.nup_cols = 2;
        s.nup_rows = 2;
        s.nup_gap_h_mm = 10.0;
        s.nup_gap_v_mm = 6.0;
        s.duplex = DuplexMode::ManualLongEdge;
        s.duplex_mirror_back_columns = true;

        let sheets = build_print_sheets(&[0, 1, 2, 3, 4, 5], &s);
        assert_eq!(sheets.len(), 2);
        assert!(!sheets[0].is_back_side);
        assert_eq!(sheets[0].pages, vec![0, 1, 2, 3]);
        assert!(sheets[1].is_back_side);
        assert_eq!(sheets[1].pages, vec![4, 5]);

        let front_layout = compute_sheet_layout(&sheets[0], &vec![(595.28, 841.89); 4], &s);
        assert_eq!(front_layout.cells.len(), 4);
        // Cell 0 (left) + gap 10mm + Cell 1 (right)
        let gap_x = front_layout.cells[1].cell_rect_mm[0]
            - (front_layout.cells[0].cell_rect_mm[0] + front_layout.cells[0].cell_rect_mm[2]);
        assert!((gap_x - 10.0).abs() < 1e-4);
        let gap_y = front_layout.cells[2].cell_rect_mm[1]
            - (front_layout.cells[0].cell_rect_mm[1] + front_layout.cells[0].cell_rect_mm[3]);
        assert!((gap_y - 6.0).abs() < 1e-4);

        // Back sheet mirrors columns horizontally so slot 0 sits on right column
        let back_layout = compute_sheet_layout(&sheets[1], &vec![(595.28, 841.89); 2], &s);
        assert!(back_layout.cells[0].cell_rect_mm[0] > back_layout.cells[1].cell_rect_mm[0]);
    }
}
