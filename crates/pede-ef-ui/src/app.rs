use crate::branding::{show_small_logotype};
use crate::icons::{icon_button, IconKind};
use crate::layout::{show_dock_area, WorkspaceLayout};
use crate::panels::pages::show_merge_modal;
use crate::panels::render_panel_contents;
use crate::print::show_print_modal;
use crate::state::{format_byte_size, AppState, MergeEntry, MergeEntrySource};
use crate::theme::to_color32;
use crate::widgets::draw_drop_overlay;
use eframe::egui;
use pede_ef_core::ops::export::{export_document, ExportMode};
use pede_ef_core::ops::images::{add_image_to_page, insert_images_as_pages, ImagePlacement};
use pede_ef_core::SafeProject;
use pede_ef_plugin_api::PanelId;
use std::collections::BTreeMap;
use std::path::Path;

pub struct PedeEfApp {
    pub state: AppState,
    panel_rects: BTreeMap<PanelId, egui::Rect>,
}

impl PedeEfApp {
    pub fn new(initial_file: Option<&Path>, initial_theme: Option<&Path>) -> Self {
        Self {
            state: AppState::new(initial_file, initial_theme),
            panel_rects: BTreeMap::new(),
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
                        for &panel in PanelId::all_dockable() {
                            if panel == PanelId::Canvas {
                                continue;
                            }
                            let vis = self.state.layout.is_visible(panel);
                            if ui.checkbox(&mut { vis }, panel.title()).clicked() {
                                if vis {
                                    self.state.layout.dock_back(panel);
                                    if let Some(tp) = self.state.layout.dock_state.find_tab(&panel) {
                                        self.state.layout.dock_state.remove_tab(tp);
                                    }
                                } else {
                                    self.state.layout.focus_or_open(panel);
                                }
                            }
                        }
                        ui.separator();
                        if ui.button("Reset Dock Layout").clicked() {
                            self.state.layout = WorkspaceLayout::preset_default();
                            ui.close();
                        }
                        if ui.button("Save Layout").clicked() {
                            let layout_path = crate::theme::portable_root().join("workspace_layout.json");
                            self.state.layout.save(&layout_path);
                            self.state.log(format!("Saved {}", layout_path.display()));
                            ui.close();
                        }
                        if ui.button("Preferences & Themes...").clicked() {
                            self.state.focus_panel(PanelId::Settings);
                            ui.close();
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(&self.state.theme.active.name);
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
                        ui.small("v0.2.0");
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
                                        if ui.small_button("×").on_hover_text("Close tab").clicked() {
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
        let drop_pos = ctx.input(|i| i.pointer.hover_pos());
        let is_img = |p: &Path| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif"))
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
            for p in dropped {
                if is_img(p) {
                    if let Ok(bytes) = std::fs::read(p) {
                        img_blobs.push(bytes);
                    }
                } else if is_pdf(p) || p.is_dir() {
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
            return;
        }

        if over_panel(PanelId::Canvas) && self.state.handle.is_some() {
            let mut handled_img = false;
            for p in dropped {
                if is_img(p) {
                    if let Ok(bytes) = std::fs::read(p) {
                        let before = self.state.snapshot_before_mutation();
                        let page = self.state.active_page;
                        if let Some(doc) = self.state.handle.as_mut().and_then(|h| h.doc_mut()) {
                            if add_image_to_page(
                                doc,
                                page,
                                &bytes,
                                ImagePlacement {
                                    x_pt: 96.0,
                                    y_pt: 420.0,
                                    width_pt: 180.0,
                                    height_pt: 135.0,
                                    rotation_deg: 0.0,
                                },
                            )
                            .is_ok()
                            {
                                self.state.commit_mutation("Placed dropped image", before);
                                handled_img = true;
                            }
                        }
                    }
                } else if is_pdf(p) || p.is_dir() || p.extension().is_some_and(|e| e == "pedeef") {
                    self.state.open_path_in_new_tab(p);
                }
            }
            if handled_img {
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
            } else {
                self.state.open_path_in_new_tab(p);
            }
        }
    }
}

impl eframe::App for PedeEfApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        self.state.theme.poll_hot_reload();
        self.state.theme.apply_to_egui(&ctx);
        self.state.poll_render_worker(&ctx);
        self.state.poll_ocr_worker();

        // Route dropped files cleanly to the hovered surface / modal
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        self.route_dropped_files(&ctx, &dropped);

        // Global shortcuts
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::O)) {
            if let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                self.state.open_path_in_new_tab(&p);
            }
        }
        if ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::S))
            && self.state.handle.is_some()
        {
            let _ = self.duplicate_save_dialog();
        } else if ctx.input(|i| i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::S))
            && self.state.handle.is_some()
        {
            self.state.show_save_modal = true;
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::P)) && self.state.handle.is_some() {
            self.state.print_state.refresh_printers();
            self.state.show_print_modal = true;
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
            self.state.undo();
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Y)) {
            self.state.redo();
        }

        self.show_menu_bar(ui);
        self.show_doc_tab_bar(ui);
        self.show_status_bar(ui);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(to_color32(&self.state.theme.active.colors.canvas_bg)))
            .show(ui, |ui| {
                let mut layout = std::mem::take(&mut self.state.layout);
                let mut render_fn = |panel_ui: &mut egui::Ui, panel_id: PanelId, is_popout: bool| {
                    render_panel_contents(panel_ui, &mut self.state, panel_id, is_popout);
                };
                show_dock_area(ui, &mut layout, &mut render_fn, &mut self.panel_rects);
                self.state.layout = layout;
            });

        show_merge_modal(&ctx, &mut self.state);
        show_print_modal(&ctx, &mut self.state);
        crate::watermark::show_watermark_modal(&ctx, &mut self.state);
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
            || (self.state.handle.is_some()
                && (self.state.render_worker.has_pending()
                    || self.state.last_zoom_change_time.is_some()))
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(24));
        }
    }

    fn on_exit(&mut self) {
        let layout_path = crate::theme::portable_root().join("workspace_layout.json");
        self.state.layout.save(&layout_path);
    }
}
