use crate::branding::{show_small_logotype};
use crate::icons::{icon_button, small_icon_button, IconKind};
use crate::layout::{predict_target_rect, show_dock_area, PanelOpenTarget, WorkspaceLayout};
use crate::panels::pages::show_merge_modal;
use crate::panels::render_panel_contents;
use crate::print::show_print_modal;
use crate::state::{format_byte_size, AppState, MergeEntry, MergeEntrySource};
use crate::theme::to_color32;
use crate::widgets::draw_drop_overlay;
use eframe::egui;
use pede_ef_core::ops::codes::{scan_codes_in_bytes, scan_codes_in_image};
use pede_ef_core::ops::export::{export_document, ExportMode};
use pede_ef_core::ops::images::{add_image_to_page, insert_images_as_pages};
use pede_ef_core::ops::links::{add_link, LinkTarget};
use pede_ef_core::ops::merge::{merge_pdfs, MergeInput, MergeSourceSpec};
use pede_ef_core::ops::svg::{add_svg_to_page, SvgPlacement};
use pede_ef_core::ops::text::{add_text_box, TextAlign, TextBoxSpec};
use pede_ef_core::SafeProject;
use pede_ef_plugin_api::PanelId;
use pede_ef_render::{ImageExtractMode, ObjectTransform, VisualObjectKind};
use std::collections::BTreeMap;
use std::path::Path;

pub struct PedeEfApp {
    pub state: AppState,
    panel_rects: BTreeMap<PanelId, egui::Rect>,
    dock_area_rect: egui::Rect,
    last_pointer_pos: Option<egui::Pos2>,
    applied_fullscreen: bool,
}

impl PedeEfApp {
    pub fn new(initial_file: Option<&Path>, initial_theme: Option<&Path>) -> Self {
        Self::new_with_options(&crate::LaunchOptions {
            initial_file: initial_file.map(|p| p.to_path_buf()),
            initial_theme: initial_theme.map(|p| p.to_path_buf()),
            ..Default::default()
        })
    }

    pub fn new_with_options(opts: &crate::LaunchOptions) -> Self {
        let state = AppState::new_with_options(opts);
        let applied_fullscreen = state.window_fullscreen;
        Self {
            state,
            panel_rects: BTreeMap::new(),
            dock_area_rect: egui::Rect::NOTHING,
            last_pointer_pos: None,
            applied_fullscreen,
        }
    }

    fn show_menu_bar(&mut self, ui: &mut egui::Ui) {
        let bg = to_color32(&self.state.theme.active.colors.toolbar_bg);
        egui::Panel::top("pede_ef_menubar")
            .frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    show_small_logotype(ui, &self.state.theme.active, 16.0)
                        .on_hover_text("pede-ef - pdf editor");
                    ui.separator();
                    ui.menu_button("File", |ui| {
                        if ui.button("Open PDF / Project... (Ctrl+O)").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .pick_file()
                            {
                                self.state.open_path_in_new_tab(&p);
                            }
                            ui.close();
                        }
                        if ui.button("New Tab (+ Start Screen)").clicked() {
                            self.state.new_empty_tab();
                            ui.close();
                        }
                        if ui.button("Open .pedeef Safe Project Folder...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.state.open_path(&dir);
                            }
                            ui.close();
                        }
                        if ui.button("New Blank PDF").clicked() {
                            self.state.new_blank_pdf();
                            ui.close();
                        }
                        ui.separator();
                        let has_doc = self.state.handle.is_some();
                        let has_path = self.state.active_file_path().is_some();
                        if ui
                            .add_enabled(has_doc, egui::Button::new("Save... (Ctrl+S)"))
                            .clicked()
                        {
                            self.state.show_save_modal = true;
                            ui.close();
                        }
                        if ui
                            .add_enabled(has_path, egui::Button::new("Save to Current File"))
                            .clicked()
                        {
                            self.state.save_in_place();
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                has_doc,
                                egui::Button::new("Save as New Copy & Switch... (Ctrl+Shift+S)"),
                            )
                            .clicked()
                        {
                            let _ = self.duplicate_save_dialog();
                            ui.close();
                        }
                        if ui.button("Save .pedeef Safe Project...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.save_safe_project(&dir);
                            }
                            ui.close();
                        }
                        if ui.button("Export (Original Context Incremental)...").clicked() {
                            self.export_dialog(ExportMode::OriginalContextIncremental);
                            ui.close();
                        }
                        if ui.button("Export (Clean Repack)...").clicked() {
                            self.export_dialog(ExportMode::CleanRepack);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Combine / Merge PDFs & Images...").clicked() {
                            self.state.show_merge_modal = true;
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(self.state.handle.is_some(), egui::Button::new("Print... (Ctrl+P)"))
                            .clicked()
                        {
                            self.state.print_state.refresh_printers();
                            self.state.show_print_modal = true;
                            ui.close();
                        }
                    });

                    ui.menu_button("Edit", |ui| {
                        if ui.add_enabled(self.state.history.can_undo(), egui::Button::new("Undo (Ctrl+Z)")).clicked() {
                            self.state.undo();
                            ui.close();
                        }
                        if ui.add_enabled(self.state.history.can_redo(), egui::Button::new("Redo (Ctrl+Y)")).clicked() {
                            self.state.redo();
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(
                                self.state.handle.is_some(),
                                egui::Button::new("Find & Replace... (Ctrl+F)"),
                            )
                            .clicked()
                        {
                            self.state.open_find_panel();
                            ui.close();
                        }
                    });

                    ui.menu_button("Tools & MCP", |ui| {
                        let has_doc = self.state.handle.is_some();
                        if ui
                            .add_enabled(
                                has_doc && !self.state.ocr_in_progress,
                                egui::Button::new("OCR Scan Current Page"),
                            )
                            .clicked()
                        {
                            self.state.start_ocr_scan(vec![self.state.active_page], None);
                            ui.close();
                        }
                        if ui
                            .add_enabled(has_doc, egui::Button::new("Add Customizable Watermark..."))
                            .clicked()
                        {
                            self.state.show_watermark_modal = true;
                            ui.close();
                        }
                        if ui.button("Layers Panel").clicked() {
                            self.state.focus_panel(PanelId::Layers);
                            ui.close();
                        }
                        if ui.button("Tables & Spreadsheets...").clicked() {
                            self.state.focus_panel(PanelId::Tables);
                            ui.close();
                        }
                        if ui.button("Formulas Extractor...").clicked() {
                            self.state.focus_panel(PanelId::Formulas);
                            ui.close();
                        }
                        if ui.button("QR & Barcodes Studio...").clicked() {
                            self.state.focus_panel(PanelId::Codes);
                            ui.close();
                        }
                        if ui.button("Webcam PDF Scanner...").clicked() {
                            self.state.focus_panel(PanelId::Scanner);
                            ui.close();
                        }
                        if ui.button("Keyboard Shortcuts...").clicked() {
                            self.state.focus_panel(PanelId::Shortcuts);
                            ui.close();
                        }
                        if ui.button("Metadata, Signatures & Versions").clicked() {
                            self.state.focus_panel(PanelId::Metadata);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("MCP Server Setup & Guide...").clicked() {
                            self.state.focus_panel(PanelId::Mcp);
                            ui.close();
                        }
                    });

                    ui.menu_button("View / Panels", |ui| {
                        ui.set_min_width(340.0);
                        if ui.button("Start Presentation (F5)").clicked() {
                            self.state.start_presentation(false);
                            ui.close();
                        }
                        if ui.button("Present from Current Page (Shift+F5)").clicked() {
                            self.state.start_presentation(true);
                            ui.close();
                        }
                        let fs_label = if self.state.window_fullscreen {
                            "Exit Fullscreen (F11)"
                        } else {
                            "Toggle Fullscreen (F11)"
                        };
                        if ui.button(fs_label).clicked() {
                            self.state.toggle_fullscreen();
                            ui.close();
                        }
                        ui.separator();
                        ui.small("Hover any panel row or button to preview area (including closed panels):");
                        ui.horizontal(|ui| {
                            ui.small(egui::RichText::new("Panel").weak());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.small(egui::RichText::new("Side / Window").weak());
                            });
                        });
                        ui.separator();
                        let accent = to_color32(&self.state.theme.active.colors.accent);
                        for &panel in PanelId::all_dockable() {
                            if panel == PanelId::Canvas {
                                continue;
                            }
                            let vis = self.state.layout.is_visible(panel);
                            let effective_target = if self.state.layout.is_popped_out(panel) {
                                PanelOpenTarget::PopOutWindow
                            } else {
                                self.state.panel_effective_target(panel)
                            };
                            let mut hovered_specific: Option<PanelOpenTarget> = None;
                            let row_resp = ui.horizontal(|ui| {
                                let mut checked = vis;
                                let cb_resp = ui.checkbox(&mut checked, panel.title());
                                if cb_resp.clicked() {
                                    if vis {
                                        self.state.layout.popped_out.retain(|e| e.panel != panel);
                                        if let Some(tp) = self.state.layout.dock_state.find_tab(&panel) {
                                            self.state.layout.dock_state.remove_tab(tp);
                                        }
                                        if panel == PanelId::Find {
                                            self.state.layout.find_docked_by_user = false;
                                        }
                                    } else {
                                        self.state.focus_panel(panel);
                                    }
                                    self.state.visible_panels_snapshot = self.state.layout.visible_panels();
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    // Iterated right-to-left so visual order left-to-right is L R T B C Win.
                                    for &opt in PanelOpenTarget::placement_buttons().iter().rev() {
                                        let is_sel = effective_target == opt;
                                        let min_w = if opt == PanelOpenTarget::PopOutWindow {
                                            30.0
                                        } else {
                                            20.0
                                        };
                                        let mut btn = egui::Button::new(
                                            egui::RichText::new(opt.short_label()).size(10.5),
                                        )
                                        .min_size(egui::vec2(min_w, 18.0));
                                        if is_sel {
                                            btn = btn
                                                .fill(accent.linear_multiply(0.28))
                                                .stroke(egui::Stroke::new(1.0, accent));
                                        }
                                        let bresp = ui.add(btn).on_hover_text(format!(
                                            "{} — {}",
                                            opt.label(),
                                            if vis {
                                                "click to move panel immediately"
                                            } else {
                                                "click to set open destination"
                                            }
                                        ));
                                        if bresp.hovered() {
                                            hovered_specific = Some(opt);
                                        }
                                        if bresp.clicked() {
                                            self.state.panel_open_targets.insert(panel, opt);
                                            self.state.save_display_prefs();
                                            if vis {
                                                self.state.layout.dock_panel_to_target(panel, opt);
                                                self.state.visible_panels_snapshot =
                                                    self.state.layout.visible_panels();
                                            }
                                        }
                                    }
                                });
                            });
                            if let Some(opt) = hovered_specific {
                                self.state.hovered_menu_panel = Some((panel, Some(opt)));
                            } else if row_resp.response.hovered() || row_resp.response.contains_pointer() {
                                self.state.hovered_menu_panel = Some((panel, None));
                            }
                        }
                        ui.separator();
                        if ui.button("Reset Dock Layout").clicked() {
                            self.state.layout = WorkspaceLayout::preset_default();
                            self.state.visible_panels_snapshot = self.state.layout.visible_panels();
                            ui.close();
                        }
                        if ui.button("Save Layout").clicked() {
                            let layout_path = crate::theme::portable_root().join("workspace_layout.json");
                            self.state.layout.save(&layout_path);
                            self.state.log(format!("Saved {}", layout_path.display()));
                            ui.close();
                        }
                        if ui.button("Customize Shortcuts...").clicked() {
                            self.state.focus_panel(PanelId::Shortcuts);
                            ui.close();
                        }
                        if ui.button("Preferences & Themes...").clicked() {
                            self.state.focus_panel(PanelId::Settings);
                            ui.close();
                        }
                    });

                    ui.separator();
                    crate::panels::guide_about::show_ribbon_search(ui, &mut self.state);
                    ui.separator();
                    ui.menu_button("Help", |ui| {
                        if ui
                            .button("User Guide & Examples...")
                            .on_hover_text("Open the categorized User Guide with step-by-step examples")
                            .clicked()
                        {
                            self.state.show_guide_modal = true;
                            ui.close();
                        }
                        if ui
                            .button("About pede-ef...")
                            .on_hover_text("Show version, logo, features, and portable storage info")
                            .clicked()
                        {
                            self.state.show_about_modal = true;
                            ui.close();
                        }
                        if ui
                            .button("MCP Server Setup...")
                            .on_hover_text("Open the MCP integration panel and tool catalog")
                            .clicked()
                        {
                            self.state.focus_panel(PanelId::Mcp);
                            ui.close();
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(&self.state.theme.active.name);
                        let accent = to_color32(&self.state.theme.active.colors.accent);
                        let (fs_icon, fs_tip) = if self.state.window_fullscreen {
                            (IconKind::ExitFullscreen, "Exit Fullscreen (F11)")
                        } else {
                            (IconKind::Fullscreen, "Toggle Fullscreen (F11)")
                        };
                        if small_icon_button(
                            ui,
                            fs_icon,
                            "",
                            self.state.window_fullscreen,
                            accent,
                            fs_tip,
                        )
                        .clicked()
                        {
                            self.state.toggle_fullscreen();
                        }
                        if small_icon_button(
                            ui,
                            IconKind::Present,
                            "Present",
                            false,
                            accent,
                            "Start Fullscreen Presentation (F5 from Slide 1 / Shift+F5 from current slide)",
                        )
                        .clicked()
                        {
                            let shift_down = ui.ctx().input(|i| i.modifiers.shift);
                            self.state.start_presentation(shift_down);
                        }
                    });
                });
            });
    }

    fn show_status_bar(&mut self, ui: &mut egui::Ui) {
        let bg = to_color32(&self.state.theme.active.colors.toolbar_bg);
        egui::Panel::bottom("pede_ef_statusbar")
            .frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::symmetric(8, 3)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let page_str = if self.state.page_count() > 0 {
                        format!("Page {}/{}", self.state.active_page + 1, self.state.page_count())
                    } else {
                        "No file".into()
                    };
                    ui.small(page_str);
                    ui.separator();
                    ui.small(format!("Zoom: {:.0}%", self.state.zoom * 100.0));
                    ui.separator();
                    ui.small(if self.state.renderer.is_pdfium_active() {
                        "Renderer: PDFium"
                    } else {
                        "Renderer: Wireframe"
                    });
                    if self.state.handle.is_some() {
                        ui.separator();
                        let pot = self.state.potential_file_size_bytes();
                        let size_lbl = match (self.state.disk_file_size_bytes, pot) {
                            (Some(cur), Some(p)) => {
                                let diff = p as i64 - cur as i64;
                                let delta = if diff > 0 {
                                    format!("+{}", format_byte_size(diff as u64))
                                } else if diff < 0 {
                                    format!("-{}", format_byte_size((-diff) as u64))
                                } else {
                                    "±0 B".into()
                                };
                                format!(
                                    "Size: {} -> Potential: {} ({delta})",
                                    format_byte_size(cur),
                                    format_byte_size(p)
                                )
                            }
                            (Some(cur), None) => format!("Size: {}", format_byte_size(cur)),
                            (None, Some(p)) => format!("Potential Size: {}", format_byte_size(p)),
                            (None, None) => "Size: 0 B".into(),
                        };
                        ui.small(size_lbl)
                            .on_hover_text("Current file size on disk vs. potential size after your pending edits");
                    }
                    if self.state.ocr_in_progress {
                        ui.separator();
                        ui.colored_label(
                            to_color32(&self.state.theme.active.colors.accent),
                            "OCR scanning...",
                        );
                    }
                    ui.separator();
                    ui.small(&self.state.status_message);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(concat!("v", env!("CARGO_PKG_VERSION")));
                        show_small_logotype(ui, &self.state.theme.active, 13.0)
                            .on_hover_text("pede-ef - pdf editor");
                    });
                });
            });
    }

    fn save_safe_project(&mut self, dir: &Path) {
        let proj_dir = if dir.extension().is_some_and(|e| e == "pedeef") {
            dir.to_path_buf()
        } else {
            dir.join("workspace.pedeef")
        };
        let src_path = self.state.active_file_path();
        let Some(bytes) = self.state.latest_pdf_bytes() else {
            return;
        };
        match SafeProject::create_new(&proj_dir, src_path.as_deref()) {
            Ok(mut proj) => {
                if proj.save_working_snapshot(&bytes).is_ok() {
                    self.state.project = Some(proj);
                    self.state.log(format!("Saved safe project to {}", proj_dir.display()));
                }
            }
            Err(e) => self.state.log(format!("Save project failed: {e}")),
        }
    }

    fn duplicate_save_dialog(&mut self) -> bool {
        if self.state.handle.is_none() {
            return false;
        }
        let default_name = self
            .state
            .tabs
            .get(self.state.active_tab_idx)
            .map(|t| {
                let stem = t.title.strip_suffix(".pdf").unwrap_or(&t.title);
                format!("{stem}_edited.pdf")
            })
            .unwrap_or_else(|| "edited_copy.pdf".into());
        if let Some(dest) = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .set_file_name(&default_name)
            .save_file()
        {
            self.state.save_as_duplicate_and_switch(&dest);
            return true;
        }
        false
    }

    fn show_save_modal(&mut self, ctx: &egui::Context) {
        if !self.state.show_save_modal {
            return;
        }
        let mut open = self.state.show_save_modal;
        let current_path = self.state.active_file_path();
        let has_path = current_path.is_some();

        egui::Window::new("Save PDF Changes")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(430.0)
            .show(ctx, |ui| {
                ui.strong("Choose how to save your edits:");
                ui.add_space(4.0);
                if let Some(p) = &current_path {
                    ui.small(format!("Current file: {}", p.display()));
                } else {
                    ui.small("Current file: Unsaved / Blank document (save as a new file below)");
                }
                ui.separator();

                if ui
                    .add_enabled(
                        has_path,
                        egui::Button::new("Save Edits to Current File (Overwrite In-Place)"),
                    )
                    .clicked()
                {
                    self.state.save_in_place();
                    self.state.show_save_modal = false;
                }
                ui.small("Writes changes directly back into the currently opened PDF.");
                ui.add_space(8.0);

                if ui
                    .button("Save Edits as New Duplicate File & Switch Active File...")
                    .clicked()
                {
                    if self.duplicate_save_dialog() {
                        self.state.show_save_modal = false;
                    }
                }
                ui.small("Creates a separate PDF copy with your edits and immediately switches this tab to it.");
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.state.show_save_modal = false;
                    }
                });
            });

        if !open {
            self.state.show_save_modal = false;
        }
    }

    fn export_dialog(&mut self, mode: ExportMode) {
        if self.state.handle.is_none() {
            return;
        }
        self.state.ensure_core_synced();
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .set_file_name("exported.pdf")
            .save_file()
        {
            if let Some(h) = &mut self.state.handle {
                match export_document(h, &path, mode) {
                    Ok(stats) => {
                        self.state.log(format!(
                            "Exported {:?} ({} bytes) to {}",
                            stats.mode, stats.bytes_written, stats.output_path
                        ));
                    }
                    Err(e) => self.state.log(format!("Export failed: {e}")),
                }
            }
        }
    }
}

impl PedeEfApp {
    fn show_doc_tab_bar(&mut self, ui: &mut egui::Ui) {
        let bg = to_color32(&self.state.theme.active.colors.panel_bg);
        let accent = to_color32(&self.state.theme.active.colors.accent);
        let border = to_color32(&self.state.theme.active.colors.border_strong);

        let bar_resp = egui::Panel::top("pede_ef_doc_tabs")
            .frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::symmetric(6, 3)))
            .show(ui, |ui| {
                let pointer_released = ui.ctx().input(|i| i.pointer.any_released());
                let mut switch_to = None;
                let mut close_idx = None;
                let mut reorder_swap: Option<(usize, usize)> = None;

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for i in 0..self.state.tabs.len() {
                        let tab_id = self.state.tabs[i].id;
                        let title = self.state.tabs[i].title.clone();
                        let is_active = i == self.state.active_tab_idx;
                        let dirty = if is_active {
                            self.state.is_dirty
                        } else {
                            self.state.tabs[i].snapshot.as_ref().is_some_and(|s| s.is_dirty)
                        };
                        let display_title = if dirty {
                            format!("{title} *")
                        } else {
                            title.clone()
                        };
                        let is_renaming = self.state.renaming_tab_id == Some(tab_id);

                        let fill = if is_active {
                            accent.linear_multiply(0.22)
                        } else {
                            ui.visuals().widgets.inactive.weak_bg_fill
                        };
                        let stroke = if is_active {
                            egui::Stroke::new(1.2, accent)
                        } else {
                            egui::Stroke::new(1.0, border)
                        };

                        let frame_resp = egui::Frame::NONE
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if is_renaming {
                                        let r = ui.add(
                                            egui::TextEdit::singleline(&mut self.state.rename_tab_buffer)
                                                .desired_width(130.0),
                                        );
                                        if !r.has_focus() {
                                            r.request_focus();
                                        }
                                        let enter = ui.input(|ip| ip.key_pressed(egui::Key::Enter));
                                        let esc = ui.input(|ip| ip.key_pressed(egui::Key::Escape));
                                        if esc {
                                            self.state.renaming_tab_id = None;
                                        } else if enter || r.lost_focus() {
                                            let next_name = self.state.rename_tab_buffer.trim().to_string();
                                            if !next_name.is_empty() {
                                                self.state.tabs[i].title = next_name;
                                            }
                                            self.state.renaming_tab_id = None;
                                        }
                                    } else {
                                        let lbl_resp = ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&display_title)
                                                    .color(if is_active {
                                                        accent
                                                    } else {
                                                        ui.visuals().text_color()
                                                    }),
                                            )
                                            .sense(egui::Sense::click_and_drag()),
                                        );
                                        if lbl_resp.double_clicked() {
                                            self.state.renaming_tab_id = Some(tab_id);
                                            self.state.rename_tab_buffer = title.clone();
                                        } else if lbl_resp.clicked() {
                                            switch_to = Some(i);
                                        }
                                        if lbl_resp.drag_started() {
                                            self.state.dragging_tab_id = Some(tab_id);
                                        }
                                        let _ = lbl_resp.on_hover_text(
                                            "Click to switch | Double-click to rename | Drag to Combine / reorder",
                                        );
                                    }

                                    if self.state.tabs.len() > 1 || self.state.handle.is_some() {
                                        if crate::icons::danger_icon_button(
                                            ui,
                                            IconKind::Close,
                                            16.0,
                                            "Close tab",
                                        )
                                        .clicked()
                                        {
                                            close_idx = Some(i);
                                        }
                                    }
                                });
                            });

                        if pointer_released {
                            if let Some(dragged_id) = self.state.dragging_tab_id {
                                if dragged_id != tab_id && frame_resp.response.hovered() {
                                    if let Some(src_i) =
                                        self.state.tabs.iter().position(|t| t.id == dragged_id)
                                    {
                                        reorder_swap = Some((src_i, i));
                                    }
                                }
                            }
                        }
                    }

                    if icon_button(
                        ui,
                        IconKind::Plus,
                        22.0,
                        false,
                        accent,
                        "Open new document tab (+)",
                    )
                    .clicked()
                    {
                        self.state.new_empty_tab();
                    }
                });

                if let Some((from, to)) = reorder_swap {
                    let active_id = self.state.tabs[self.state.active_tab_idx].id;
                    let moved = self.state.tabs.remove(from);
                    self.state.tabs.insert(to, moved);
                    if let Some(new_active) = self.state.tabs.iter().position(|t| t.id == active_id) {
                        self.state.active_tab_idx = new_active;
                    }
                }
                if let Some(i) = switch_to {
                    self.state.switch_tab(i);
                }
                if let Some(ci) = close_idx {
                    self.state.close_tab(ci);
                }
            });

        let has_os_hover = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        if has_os_hover {
            if let Some(p) = ui.ctx().input(|i| i.pointer.hover_pos()) {
                if bar_resp.response.rect.contains(p) {
                    draw_drop_overlay(
                        ui,
                        bar_resp.response.rect,
                        accent,
                        "Drop to Open in New Tab",
                        "",
                    );
                }
            }
        }
    }

    fn route_dropped_files(&mut self, ctx: &egui::Context, dropped: &[std::path::PathBuf]) {
        if dropped.is_empty() {
            return;
        }
        let drop_pos = ctx.input(|i| {
            i.pointer
                .hover_pos()
                .or(i.pointer.latest_pos())
                .or(i.pointer.interact_pos())
                .or(self.last_pointer_pos)
        });
        let is_img = |p: &Path| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "tif" | "tiff"))
        };
        let is_svg = |p: &Path| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
        };
        let is_pdf = |p: &Path| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        };

        let over_panel = |id: PanelId| {
            drop_pos.is_some_and(|pos| {
                self.panel_rects.get(&id).is_some_and(|r| r.contains(pos))
            })
        };

        if self.state.show_merge_modal && !over_panel(PanelId::Pages) && !over_panel(PanelId::Clipboard) {
            for p in dropped {
                let s = p.to_string_lossy().into_owned();
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| s.clone());
                if is_img(p) {
                    self.state.merge_entries.push(MergeEntry {
                        source: MergeEntrySource::ImageFile(s),
                        display_name: name,
                        pages_spec: "1".into(),
                    });
                } else if is_pdf(p) {
                    self.state.merge_entries.push(MergeEntry {
                        source: MergeEntrySource::PdfFile(s),
                        display_name: name,
                        pages_spec: String::new(),
                    });
                }
            }
            self.state.log(format!("Added {} dropped file(s) to Combine list", dropped.len()));
            return;
        }

        if over_panel(PanelId::Scanner) {
            let mut added = 0usize;
            for p in dropped {
                if is_img(p) {
                    if let Ok(bytes) = std::fs::read(p) {
                        if let Ok(dyn_img) = image::load_from_memory(&bytes) {
                            let rgba = dyn_img.to_rgba8();
                            let mut opts = self.state.scanner_state.live_options.clone();
                            opts.flip_horizontal = false;
                            if let Some(q) = pede_ef_core::ops::scan::detect_document_quad(&rgba) {
                                opts.quad = q;
                            }
                            let label = p
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "Photo".into());
                            self.state.scanner_state.capture_image(rgba, opts, label);
                            added += 1;
                        }
                    }
                }
            }
            if added > 0 {
                self.state.scanner_state.selected_staged_idx =
                    Some(self.state.scanner_state.staged_pages.len() - 1);
                self.state.log(format!("Loaded {added} dropped image(s) into Webcam Scanner"));
            }
            return;
        }

        if over_panel(PanelId::Clipboard) {
            for p in dropped {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Item".into());
                if is_img(p) {
                    if let Ok(bytes) = std::fs::read(p) {
                        self.state.add_external_image_to_clipboard(bytes, name);
                    }
                } else if let Ok(txt) = std::fs::read_to_string(p) {
                    self.state.add_external_text_to_clipboard(txt);
                }
            }
            return;
        }

        if over_panel(PanelId::Pages) && self.state.handle.is_some() {
            let mut img_blobs = Vec::new();
            let mut pdf_paths = Vec::new();
            for p in dropped {
                if is_img(p) {
                    if let Ok(bytes) = std::fs::read(p) {
                        img_blobs.push(bytes);
                    }
                } else if is_pdf(p) {
                    pdf_paths.push(p.to_path_buf());
                } else if p.is_dir() {
                    self.state.open_path_in_new_tab(p);
                }
            }
            if !img_blobs.is_empty() {
                let before = self.state.snapshot_before_mutation();
                let insert_at = self.state.active_page + 1;
                let paper = self.state.target_paper;
                if let Some(doc) = self.state.handle.as_mut().and_then(|h| h.doc_mut()) {
                    if insert_images_as_pages(doc, &img_blobs, insert_at, Some(paper)).is_ok() {
                        self.state.commit_mutation(
                            format!("Inserted {} dropped image page(s)", img_blobs.len()),
                            before,
                        );
                    }
                }
            }
            if !pdf_paths.is_empty() {
                let merged = if let Some(cur_doc) = self.state.handle.as_ref().and_then(|h| h.doc()) {
                    let mut inputs: Vec<MergeInput<'_>> = vec![MergeInput::Document {
                        doc: cur_doc,
                        pages: None,
                    }];
                    for path in &pdf_paths {
                        inputs.push(MergeInput::Path(MergeSourceSpec {
                            path: path.clone(),
                            pages: None,
                        }));
                    }
                    merge_pdfs(&inputs)
                } else {
                    Err(pede_ef_core::CoreError::Operation("No active document".into()))
                };
                match merged {
                    Ok(mut new_doc) => {
                        if let Ok(new_bytes) = Self::serialize_lopdf_doc(&mut new_doc) {
                            self.state.apply_pdfium_mutation(
                                format!("Appended {} dropped PDF file(s) to pages", pdf_paths.len()),
                                new_bytes,
                            );
                        }
                    }
                    Err(e) => self.state.log(format!("Append dropped PDF failed: {e}")),
                }
            }
            return;
        }

        if over_panel(PanelId::Canvas) && self.state.handle.is_some() {
            let mut handled = false;
            for p in dropped {
                if is_img(p) {
                    if let Ok(bytes) = std::fs::read(p) {
                        let placement = crate::state::fit_image_placement(&bytes, 96.0, 420.0, 180.0, false);
                        let before = self.state.snapshot_before_mutation();
                        let page = self.state.active_page;
                        if let Some(doc) = self.state.handle.as_mut().and_then(|h| h.doc_mut()) {
                            if add_image_to_page(doc, page, &bytes, placement).is_ok() {
                                self.state.commit_mutation("Placed dropped image", before);
                                handled = true;
                            }
                        }
                    }
                } else if is_svg(p) {
                    if let Ok(svg_text) = std::fs::read_to_string(p) {
                        let before = self.state.snapshot_before_mutation();
                        let page = self.state.active_page;
                        if let Some(doc) = self.state.handle.as_mut().and_then(|h| h.doc_mut()) {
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
                                Ok(_) => {
                                    self.state.commit_mutation("Placed dropped SVG vector", before);
                                    handled = true;
                                }
                                Err(e) => self.state.log(format!("SVG drop failed: {e}")),
                            }
                        }
                    }
                } else if is_pdf(p) || p.is_dir() || p.extension().is_some_and(|e| e == "pedeef") {
                    self.state.open_path_in_new_tab(p);
                    handled = true;
                }
            }
            if handled {
                return;
            }
        }

        for p in dropped {
            if is_img(p) && self.state.handle.is_some() {
                if let Ok(bytes) = std::fs::read(p) {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "Image".into());
                    self.state.add_external_image_to_clipboard(bytes, name);
                }
            } else if is_svg(p) && self.state.handle.is_some() {
                if let Ok(svg_text) = std::fs::read_to_string(p) {
                    self.state.add_external_text_to_clipboard(svg_text);
                }
            } else {
                self.state.open_path_in_new_tab(p);
            }
        }
    }

    fn serialize_lopdf_doc(doc: &lopdf::Document) -> anyhow::Result<Vec<u8>> {
        let mut clone = doc.clone();
        let mut buf = Vec::new();
        clone.save_to(&mut buf)?;
        Ok(buf)
    }
}

impl eframe::App for PedeEfApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        if let Some(p) = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos())) {
            self.last_pointer_pos = Some(p);
        }
        self.state.hovered_menu_panel = None;
        self.state.theme.poll_hot_reload();
        self.state.theme.apply_to_egui(&ctx);
        self.state.poll_render_worker(&ctx);
        // Sync OS fullscreen state only on transitions to avoid redundant winit commands.
        if self.state.window_fullscreen != self.applied_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.state.window_fullscreen));
            self.applied_fullscreen = self.state.window_fullscreen;
        }

        // Route dropped files cleanly to the hovered surface / modal
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });

        // Dedicated full-bleed Presentation Mode bypasses all editor chrome, dock panels, pop-outs, and modals.
        let mut skip_global_shortcuts = false;
        if self.state.presentation.active {
            if !dropped.is_empty() {
                for p in &dropped {
                    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                        || p.extension().is_some_and(|e| e == "pedeef")
                        || p.is_dir()
                    {
                        self.state.open_path(p);
                        break;
                    }
                }
            }
            if !ctx.egui_wants_keyboard_input()
                && self.state.shortcuts.is_pressed("view.fullscreen", &ctx)
            {
                self.state.exit_presentation();
                skip_global_shortcuts = true;
            } else {
                crate::presentation::show_presentation_view(ui, &mut self.state);
                if self.state.window_fullscreen != self.applied_fullscreen {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                        self.state.window_fullscreen,
                    ));
                    self.applied_fullscreen = self.state.window_fullscreen;
                }
                return;
            }
        }

        self.state.poll_ocr_worker();
        self.state.poll_box_ocr_worker();
        if self.state.scanner_state.is_streaming()
            && !self.state.layout.is_visible(PanelId::Scanner)
        {
            self.state.scanner_state.stop_camera();
        }
        self.route_dropped_files(&ctx, &dropped);

        // Universal Copy / Cut / Paste across all non-text-input tabs (`egui-winit` turns Ctrl+C/X/V into Event::Copy/Cut/Paste)
        if !ctx.egui_wants_keyboard_input() && self.state.handle.is_some() {
            let events = ctx.input(|i| i.events.clone());
            let mut did_copy = false;
            let mut did_cut = false;
            let mut paste_text: Option<String> = None;
            let mut paste_img = None;
            let mut want_paste_event = false;
            for ev in events {
                match ev {
                    egui::Event::Copy => did_copy = true,
                    egui::Event::Cut => did_cut = true,
                    egui::Event::Paste(s) => {
                        want_paste_event = true;
                        paste_text = Some(s);
                    }
                    egui::Event::PasteImage(img) => {
                        want_paste_event = true;
                        paste_img = Some(img);
                    }
                    _ => {}
                }
            }
            let paste_in_place = ctx.input(|i| {
                (i.modifiers.ctrl || i.modifiers.command)
                    && i.modifiers.shift
                    && !i.modifiers.alt
                    && i.key_pressed(egui::Key::V)
            });
            if did_copy {
                self.state.copy_selection_to_clipboard();
            } else if did_cut {
                self.state.copy_selection_to_clipboard();
                crate::canvas::apply_object_transform(
                    &mut self.state,
                    ObjectTransform::Delete,
                    "Cut selection to Clipboard",
                );
            } else if want_paste_event || paste_in_place {
                self.state
                    .paste_universal(paste_in_place, paste_text, paste_img, None);
            }
        }

        // Global shortcuts (default + customized + mod bindings when not capturing or typing)
        if !skip_global_shortcuts
            && !ctx.egui_wants_keyboard_input()
            && self.state.recording_shortcut_id.is_none()
        {
            if self.state.shortcuts.is_pressed("view.find", &ctx)
                || ctx.input(|i| {
                    (i.modifiers.ctrl || i.modifiers.command)
                        && (i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::H))
                })
            {
                if self.state.handle.is_some() {
                    self.state.find_replace_expanded = true;
                    self.state.open_find_panel();
                }
            } else if self.state.shortcuts.is_pressed("file.open", &ctx) {
                if let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                    self.state.open_path_in_new_tab(&p);
                }
            } else if self.state.shortcuts.is_pressed("file.save_dup", &ctx) {
                if self.state.handle.is_some() {
                    let _ = self.duplicate_save_dialog();
                }
            } else if self.state.shortcuts.is_pressed("file.save", &ctx) {
                if self.state.handle.is_some() {
                    self.state.show_save_modal = true;
                }
            } else if self.state.shortcuts.is_pressed("file.print", &ctx) {
                if self.state.handle.is_some() {
                    self.state.print_state.refresh_printers();
                    self.state.show_print_modal = true;
                }
            } else if self.state.shortcuts.is_pressed("edit.undo", &ctx) {
                self.state.undo();
            } else if self.state.shortcuts.is_pressed("edit.redo", &ctx) {
                self.state.redo();
            } else if self.state.shortcuts.is_pressed("view.present_current", &ctx) {
                self.state.start_presentation(true);
            } else if self.state.shortcuts.is_pressed("view.present_start", &ctx) {
                self.state.start_presentation(false);
            } else if self.state.shortcuts.is_pressed("view.fullscreen", &ctx) {
                self.state.toggle_fullscreen();
            } else if self.state.shortcuts.is_pressed("view.command_search", &ctx) {
                self.state.ribbon_search_focus_req = true;
            } else {
                let custom_hit = self
                    .state
                    .shortcuts
                    .entries
                    .iter()
                    .find(|e| (e.is_custom || e.id.starts_with("mod.")) && e.chord.as_ref().is_some_and(|ch| ch.pressed_in(&ctx)))
                    .map(|e| e.command_id.clone());
                if let Some(cmd_id) = custom_hit {
                    crate::panels::guide_about::execute_command_id(&mut self.state, &cmd_id);
                }
            }
        } else if ctx.input(|i| i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::K)) {
            self.state.ribbon_search_focus_req = true;
        }

        self.show_menu_bar(ui);
        self.show_doc_tab_bar(ui);
        self.show_status_bar(ui);

        self.panel_rects.clear();
        {
            let pre_actions: Vec<_> = self.state.pending_layout_actions.drain(..).collect();
            for act in pre_actions {
                self.state.layout.apply_action(act);
            }
            self.state.visible_panels_snapshot = self.state.layout.visible_panels();
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(to_color32(&self.state.theme.active.colors.canvas_bg)))
            .show(ui, |ui| {
                self.dock_area_rect = ui.max_rect();
                let mut layout = std::mem::take(&mut self.state.layout);
                let theme_spec_snapshot = self.state.theme.active.clone();
                let mut render_fn = |panel_ui: &mut egui::Ui, panel_id: PanelId, is_popout: bool| {
                    render_panel_contents(panel_ui, &mut self.state, panel_id, is_popout);
                };
                show_dock_area(
                    ui,
                    &mut layout,
                    &theme_spec_snapshot,
                    &mut render_fn,
                    &mut self.panel_rects,
                );
                self.state.layout = layout;
                let post_actions: Vec<_> = self.state.pending_layout_actions.drain(..).collect();
                for act in post_actions {
                    self.state.layout.apply_action(act);
                }
                self.state.visible_panels_snapshot = self.state.layout.visible_panels();
            });

        show_merge_modal(&ctx, &mut self.state);
        show_print_modal(&ctx, &mut self.state);
        crate::watermark::show_watermark_modal(&ctx, &mut self.state);
        show_add_link_modal(&ctx, &mut self.state);
        show_code_scan_modal(&ctx, &mut self.state);
        show_calibrate_modal(&ctx, &mut self.state);
        crate::panels::guide_about::show_guide_modal(&ctx, &mut self.state);
        crate::panels::guide_about::show_about_modal(&ctx, &mut self.state);
        self.show_save_modal(&ctx);

        // Floating lightweight drag ghost badge when dragging a Tab, Clipboard item, or Page card
        if self.state.dragging_tab_id.is_some()
            || self.state.dragging_clipboard_id.is_some()
            || self.state.dragging_page_idx.is_some()
        {
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                let label = if let Some(tid) = self.state.dragging_tab_id {
                    format!(
                        "Tab: {}",
                        self.state.tab_title_by_id(tid).unwrap_or("Document")
                    )
                } else if let Some(cid) = self.state.dragging_clipboard_id {
                    self.state
                        .clipboard_items
                        .iter()
                        .find(|c| c.id == cid)
                        .map(|c| c.label.clone())
                        .unwrap_or_else(|| "Clipboard Item".into())
                } else if let Some(pi) = self.state.dragging_page_idx {
                    format!("Page {}", pi + 1)
                } else {
                    String::new()
                };
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::unique("pede_ef_drag_ghost"),
                ));
                let badge = egui::Rect::from_min_size(pos + egui::vec2(12.0, 12.0), egui::vec2(170.0, 24.0));
                painter.rect_filled(badge, 4.0, to_color32(&self.state.theme.active.colors.accent));
                painter.text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(11.5),
                    egui::Color32::WHITE,
                );
            }
            if !ctx.input(|i| i.pointer.any_down()) {
                self.state.dragging_tab_id = None;
                self.state.dragging_clipboard_id = None;
                self.state.dragging_page_idx = None;
                self.state.dragging_layer_obj_idx = None;
            }
        } else if self.state.dragging_layer_obj_idx.is_some()
            && !ctx.input(|i| i.pointer.any_down())
        {
            self.state.dragging_layer_obj_idx = None;
        }

        if self.state.ocr_in_progress
            || self.state.box_ocr_in_progress
            || (self.state.handle.is_some()
                && (self.state.render_worker.has_pending()
                    || self.state.last_zoom_change_time.is_some()))
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(24));
        }

        // Hover highlight overlay when hovering a panel entry or target button inside View / Panels menu
        if let Some((hp, target_override)) = self.state.hovered_menu_panel {
            let accent = to_color32(&self.state.theme.active.colors.accent);
            let warn_col = to_color32(&self.state.theme.active.colors.warning);
            let (prect, highlight_col, badge_txt) = if let Some(tgt) = target_override {
                let r = predict_target_rect(self.dock_area_rect, hp, tgt, &self.panel_rects);
                (
                    r,
                    accent,
                    format!(
                        "{} -> {} · {:.0} × {:.0} px",
                        hp.title(),
                        tgt.label(),
                        r.width(),
                        r.height()
                    ),
                )
            } else if let Some((r, sib_opt)) = self.state.layout.dock_leaf_rect_for(hp, &self.panel_rects) {
                let status = match sib_opt {
                    Some(sib) => format!("Tab behind {}", sib.title()),
                    None => "Active".into(),
                };
                (
                    r,
                    accent,
                    format!("{} ({status}) · {:.0} × {:.0} px", hp.title(), r.width(), r.height()),
                )
            } else if self.state.layout.is_popped_out(hp) {
                let r = predict_target_rect(
                    self.dock_area_rect,
                    hp,
                    PanelOpenTarget::PopOutWindow,
                    &self.panel_rects,
                );
                (
                    r,
                    accent,
                    format!("{} (Floating Window) · {:.0} × {:.0} px", hp.title(), r.width(), r.height()),
                )
            } else {
                let tgt = self.state.panel_effective_target(hp);
                let r = predict_target_rect(self.dock_area_rect, hp, tgt, &self.panel_rects);
                (
                    r,
                    warn_col,
                    format!(
                        "{} (Inactive · opens in {}) · {:.0} × {:.0} px",
                        hp.title(),
                        tgt.label(),
                        r.width(),
                        r.height()
                    ),
                )
            };

            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("pede_ef_panel_hover_preview"),
            ));
            painter.rect_filled(prect, 4.0, highlight_col.linear_multiply(0.16));
            painter.rect_stroke(
                prect,
                4.0,
                egui::Stroke::new(2.5, highlight_col),
                egui::StrokeKind::Inside,
            );
            let screen = ctx.content_rect();
            let badge_w = (badge_txt.len() as f32 * 6.8 + 18.0).clamp(160.0, screen.width() - 16.0);
            let raw_min = prect.left_top() + egui::vec2(8.0, 8.0);
            let bx = raw_min.x.clamp(screen.left() + 4.0, (screen.right() - badge_w - 4.0).max(screen.left() + 4.0));
            let by = raw_min.y.clamp(screen.top() + 4.0, (screen.bottom() - 28.0).max(screen.top() + 4.0));
            let badge = egui::Rect::from_min_size(egui::pos2(bx, by), egui::vec2(badge_w, 22.0));
            painter.rect_filled(badge, 4.0, highlight_col);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                badge_txt,
                egui::FontId::monospace(10.5),
                egui::Color32::WHITE,
            );
        }

        // Apply any fullscreen/presentation toggle triggered by UI buttons or shortcuts on the same frame.
        if self.state.window_fullscreen != self.applied_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.state.window_fullscreen));
            self.applied_fullscreen = self.state.window_fullscreen;
        }
    }

    fn on_exit(&mut self) {
        self.state.scanner_state.stop_camera();
        let layout_path = crate::theme::portable_root().join("workspace_layout.json");
        self.state.layout.save(&layout_path);
    }
}

pub fn open_add_link_for_selection(state: &mut AppState) {
    let indices = state.active_selected_indices();
    if indices.is_empty() {
        state.log("Select an object, text, or SVG first before adding a link");
        return;
    }
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    let mut found = false;
    for vo in &state.visual_layout.objects {
        if indices.contains(&vo.object_index) {
            found = true;
            min_x = min_x.min(vo.x_pt);
            min_y = min_y.min(vo.y_pt);
            max_x = max_x.max(vo.x_pt + vo.width_pt.max(1.0));
            max_y = max_y.max(vo.y_pt + vo.height_pt.max(1.0));
        }
    }
    if !found {
        state.log("Selected object bounds unavailable for linking");
        return;
    }
    state.link_pending_rect = Some([min_x, min_y, max_x, max_y]);
    state.show_add_link_modal = true;
}

pub fn trigger_qr_scan_selection(state: &mut AppState) {
    let Some(bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let Some(vo) = state.selected_visual_object().cloned() else {
        state.log("Select an image or barcode/QR object first to scan");
        return;
    };
    let page = state.active_page;
    let rect = [
        vo.x_pt,
        vo.y_pt,
        vo.x_pt + vo.width_pt.max(1.0),
        vo.y_pt + vo.height_pt.max(1.0),
    ];

    let mut all_codes = Vec::new();
    if vo.kind == VisualObjectKind::Image {
        for mode in [
            ImageExtractMode::RawOriginal,
            ImageExtractMode::ProcessedWhiteBg,
        ] {
            if let Ok(ext) = state
                .renderer
                .extract_visual_image(&bytes, page, vo.object_index, mode)
            {
                let mut decoded = scan_codes_in_bytes(&ext.bytes);
                all_codes.append(&mut decoded);
            }
        }
    }
    // Also render the exact page bounding box at high resolution so vector QR codes and XObjects decode reliably
    if all_codes.is_empty() {
        if let Ok(region_img) = state.renderer.render_region_image(
            &bytes,
            page,
            [
                vo.x_pt,
                vo.y_pt,
                vo.width_pt.max(8.0),
                vo.height_pt.max(8.0),
            ],
            300,
        ) {
            let mut decoded = scan_codes_in_image(&region_img);
            all_codes.append(&mut decoded);
        }
    }

    // Deduplicate identical format+text hits across extraction passes
    let mut deduped: Vec<pede_ef_core::ops::codes::DecodedCode> = Vec::new();
    for c in all_codes {
        if !deduped
            .iter()
            .any(|existing| existing.format == c.format && existing.text == c.text)
        {
            deduped.push(c);
        }
    }

    state.codes_state.decoded = deduped;
    state.codes_state.source_label = format!(
        "{:?} #{} ({:.0}x{:.0} pt)",
        vo.kind, vo.object_index, vo.width_pt, vo.height_pt
    );
    state.codes_state.source_rect = Some(rect);
    state.codes_state.active_tab = 0;
    state.focus_panel(PanelId::Codes);
    state.log(format!(
        "QR/Barcode scan found {} code(s) in object #{}",
        state.codes_state.decoded.len(),
        vo.object_index
    ));
}

fn show_add_link_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_add_link_modal {
        return;
    }
    let Some(rect) = state.link_pending_rect else {
        state.show_add_link_modal = false;
        return;
    };
    let mut open = state.show_add_link_modal;
    let mut close_now = false;
    let page_count = state.page_count().max(1);
    egui::Window::new("Embed Link on Selection")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(380.0)
        .show(ctx, |ui| {
            ui.label(format!(
                "Selection bbox: ({:.1}, {:.1}) to ({:.1}, {:.1}) pt",
                rect[0], rect[1], rect[2], rect[3]
            ));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.link_target_is_page, false, "External URL / URI");
                ui.selectable_value(&mut state.link_target_is_page, true, "Internal PDF Page");
            });
            ui.add_space(4.0);
            if state.link_target_is_page {
                let mut pg = state.link_target_page_draft.clamp(1, page_count);
                ui.horizontal(|ui| {
                    ui.label("Target page:");
                    ui.add(egui::DragValue::new(&mut pg).range(1..=page_count));
                });
                state.link_target_page_draft = pg;
            } else {
                ui.label("URL (e.g. https://... or mailto:...):");
                ui.add(
                    egui::TextEdit::singleline(&mut state.link_uri_draft)
                        .desired_width(340.0),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Embed Link").clicked() {
                    let target = if state.link_target_is_page {
                        LinkTarget::GoToPage(state.link_target_page_draft.saturating_sub(1))
                    } else {
                        LinkTarget::Uri(state.link_uri_draft.trim().to_string())
                    };
                    let valid = match &target {
                        LinkTarget::Uri(u) => !u.is_empty(),
                        LinkTarget::GoToPage(p) => *p < page_count,
                        LinkTarget::Other(s) => !s.is_empty(),
                    };
                    if valid {
                        let before = state.snapshot_before_mutation();
                        let page = state.active_page;
                        if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                            match add_link(doc, page, rect, target) {
                                Ok(_) => {
                                    state.commit_mutation("Embedded hyperlink onto selection", before);
                                    state.active_tool = crate::state::ActiveTool::Select;
                                    close_now = true;
                                }
                                Err(e) => state.log(format!("Add link failed: {e}")),
                            }
                        }
                    } else {
                        state.log("Enter a valid URL or page number first");
                    }
                }
                if ui.button("Cancel").clicked() {
                    close_now = true;
                }
            });
        });
    if !open || close_now {
        state.show_add_link_modal = false;
        state.link_pending_rect = None;
        state.active_tool = crate::state::ActiveTool::Select;
    }
}

fn show_code_scan_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_code_scan_modal {
        return;
    }
    let mut open = state.show_code_scan_modal;
    let mut close_now = false;
    let results = state.code_scan_results.clone();
    let source_label = state.code_scan_source_label.clone();
    let source_rect = state.code_scan_source_rect;

    egui::Window::new("QR & Barcode Scan Result")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(440.0)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(format!("Source: {source_label}")).small().weak());
            ui.separator();
            if results.is_empty() {
                ui.colored_label(
                    egui::Color32::from_rgb(245, 158, 11),
                    "No QR code or supported barcode detected in this selection.",
                );
                ui.label("Supported: QR, Data Matrix, Aztec, PDF417, EAN-8/13, UPC-A/E, Code 39/93/128, ITF, Codabar.");
            } else {
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    for (idx, code) in results.iter().enumerate() {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(format!("#{} {} ({})", idx + 1, code.format, code.kind.label()));
                            });
                            let mut payload = code.text.clone();
                            ui.add(
                                egui::TextEdit::multiline(&mut payload)
                                    .desired_rows(2)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Copy Payload").clicked() {
                                    if let Ok(mut cb) = arboard::Clipboard::new() {
                                        let _ = cb.set_text(code.text.clone());
                                    }
                                    state.clipboard_last_copied_os_text = Some(code.text.clone());
                                    state.add_external_text_to_clipboard(code.text.clone());
                                }
                                if let Some(uri) = &code.link {
                                    if ui.button("Open Link").clicked() {
                                        ctx.open_url(egui::OpenUrl::new_tab(uri.clone()));
                                    }
                                    if let Some(r) = source_rect {
                                        if ui.button("Embed as Clickable PDF Link").clicked() {
                                            let before = state.snapshot_before_mutation();
                                            let page = state.active_page;
                                            if let Some(doc) =
                                                state.handle.as_mut().and_then(|h| h.doc_mut())
                                            {
                                                if add_link(
                                                    doc,
                                                    page,
                                                    r,
                                                    LinkTarget::Uri(uri.clone()),
                                                )
                                                .is_ok()
                                                {
                                                    state.commit_mutation(
                                                        "Embedded scanned QR link",
                                                        before,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                                if ui.button("Insert Payload as Text Box").clicked() {
                                    let before = state.snapshot_before_mutation();
                                    let page = state.active_page;
                                    let (tx, ty) = source_rect
                                        .map(|r| (r[0], (r[1] - 24.0).max(20.0)))
                                        .unwrap_or((96.0, 120.0));
                                    let spec = TextBoxSpec {
                                        x_pt: tx,
                                        y_pt: ty,
                                        width_pt: 220.0,
                                        height_pt: 28.0,
                                        text: code.text.clone(),
                                        font_name: state.textbox_font.clone(),
                                        font_size: 10.0,
                                        color_rgb: [0, 0, 0],
                                        bg_color_rgb: None,
                                        border_color_rgb: None,
                                        rotation_deg: 0.0,
                                        align: TextAlign::Left,
                                    };
                                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut())
                                    {
                                        if add_text_box(doc, page, &spec).is_ok() {
                                            state.commit_mutation(
                                                "Inserted QR/barcode text box",
                                                before,
                                            );
                                        }
                                    }
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            }
            ui.separator();
            if ui.button("Close").clicked() {
                close_now = true;
            }
        });

    if !open || close_now {
        state.show_code_scan_modal = false;
    }
}

fn show_calibrate_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.show_calibrate_modal {
        return;
    }
    let mut open = state.show_calibrate_modal;
    let mut close_now = false;
    egui::Window::new("Calibrate 1:1 Real-Life Screen Scale")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            crate::panels::console_settings::show_ruler_calibration_widget(ui, state);
            ui.separator();
            if ui.button("Close").clicked() {
                close_now = true;
            }
        });
    if !open || close_now {
        state.show_calibrate_modal = false;
    }
}
