use eframe::egui;
use egui_dock::tab_viewer::OnCloseResponse;
use crate::branding;
use egui_dock::{DockArea, DockState, NodeIndex, NodePath, Style, TabViewer};
use pede_ef_plugin_api::PanelId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoppedPanelState {
    pub panel: PanelId,
    pub size: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutAction {
    FocusOrOpen(PanelId),
    OpenFindWindow,
    PopOut(PanelId),
    DockBack(PanelId),
    DockToolbarEdge(ToolbarEdge),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceLayout {
    pub dock_state: DockState<PanelId>,
    pub popped_out: Vec<PoppedPanelState>,
    #[serde(default)]
    pub find_docked_by_user: bool,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self::preset_default()
    }
}

impl WorkspaceLayout {
    pub fn preset_default() -> Self {
        let mut dock_state = DockState::new(vec![PanelId::Canvas]);
        let [center, _left] = dock_state
            .main_surface_mut()
            .split_left(NodeIndex::root(), 0.19, vec![PanelId::Pages, PanelId::Layers]);
        let [center, _right] = dock_state.main_surface_mut().split_right(
            center,
            0.73,
            vec![
                PanelId::Inspector,
                PanelId::Objects,
                PanelId::Measurements,
                PanelId::Clipboard,
                PanelId::History,
                PanelId::Fonts,
                PanelId::Links,
                PanelId::Sign,
                PanelId::Metadata,
            ],
        );
        let [center, _top] = dock_state
            .main_surface_mut()
            .split_above(center, 0.11, vec![PanelId::Toolbar]);
        let [_center, _bottom] = dock_state
            .main_surface_mut()
            .split_below(center, 0.78, vec![PanelId::Console, PanelId::Mcp]);

        Self {
            dock_state,
            popped_out: Vec::new(),
            find_docked_by_user: false,
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(mut layout) = serde_json::from_str::<Self>(&raw) {
                if !layout.is_visible(PanelId::Layers) {
                    layout.dock_state.push_to_focused_leaf(PanelId::Layers);
                }
                if !layout.is_visible(PanelId::Mcp) {
                    layout.dock_state.push_to_focused_leaf(PanelId::Mcp);
                }
                if !layout.is_visible(PanelId::Measurements) {
                    layout.dock_state.push_to_focused_leaf(PanelId::Measurements);
                }
                return layout;
            }
        }
        Self::preset_default()
    }

    pub fn save(&self, path: &Path) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn is_popped_out(&self, panel: PanelId) -> bool {
        self.popped_out.iter().any(|p| p.panel == panel)
    }

    pub fn is_visible(&self, panel: PanelId) -> bool {
        self.is_popped_out(panel) || self.dock_state.find_tab(&panel).is_some()
    }

    pub fn focus_or_open(&mut self, panel: PanelId) {
        if self.is_popped_out(panel) {
            return;
        }
        if let Some(tab_path) = self.dock_state.find_tab(&panel) {
            let _ = self.dock_state.set_active_tab(tab_path);
        } else {
            self.dock_state.push_to_focused_leaf(panel);
        }
    }

    pub fn pop_out(&mut self, panel: PanelId) {
        if panel == PanelId::Canvas || self.is_popped_out(panel) {
            return;
        }
        if panel == PanelId::Find {
            self.find_docked_by_user = false;
        }
        if let Some(tab_path) = self.dock_state.find_tab(&panel) {
            self.dock_state.remove_tab(tab_path);
        }
        let default_size = match panel {
            PanelId::Toolbar => [520.0, 74.0],
            PanelId::Console => [680.0, 260.0],
            PanelId::Find => [440.0, 440.0],
            _ => [360.0, 560.0],
        };
        self.popped_out.push(PoppedPanelState {
            panel,
            size: default_size,
        });
    }

    pub fn dock_back(&mut self, panel: PanelId) {
        self.popped_out.retain(|p| p.panel != panel);
        if panel == PanelId::Find {
            self.find_docked_by_user = true;
        }
        if self.dock_state.find_tab(&panel).is_none() {
            self.dock_state.push_to_focused_leaf(panel);
        }
    }

    pub fn open_find_panel(&mut self) {
        if self.find_docked_by_user && self.dock_state.find_tab(&PanelId::Find).is_some() {
            self.focus_or_open(PanelId::Find);
        } else {
            self.pop_out(PanelId::Find);
        }
    }

    pub fn visible_panels(&self) -> std::collections::BTreeSet<PanelId> {
        let mut set = std::collections::BTreeSet::new();
        for &p in PanelId::all_dockable() {
            if self.is_visible(p) {
                set.insert(p);
            }
        }
        set
    }

    pub fn apply_action(&mut self, action: LayoutAction) {
        match action {
            LayoutAction::FocusOrOpen(p) => self.focus_or_open(p),
            LayoutAction::OpenFindWindow => self.open_find_panel(),
            LayoutAction::PopOut(p) => self.pop_out(p),
            LayoutAction::DockBack(p) => self.dock_back(p),
            LayoutAction::DockToolbarEdge(edge) => self.dock_toolbar_to_edge(edge),
        }
    }

    pub fn dock_toolbar_to_edge(&mut self, edge: ToolbarEdge) {
        self.popped_out.retain(|p| p.panel != PanelId::Toolbar);
        if let Some(tab_path) = self.dock_state.find_tab(&PanelId::Toolbar) {
            self.dock_state.remove_tab(tab_path);
        }
        let surface = self.dock_state.main_surface_mut();
        match edge {
            ToolbarEdge::Top => {
                surface.split_above(NodeIndex::root(), 0.08, vec![PanelId::Toolbar]);
            }
            ToolbarEdge::Bottom => {
                surface.split_below(NodeIndex::root(), 0.92, vec![PanelId::Toolbar]);
            }
            ToolbarEdge::Left => {
                surface.split_left(NodeIndex::root(), 0.07, vec![PanelId::Toolbar]);
            }
            ToolbarEdge::Right => {
                surface.split_right(NodeIndex::root(), 0.93, vec![PanelId::Toolbar]);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarEdge {
    Top,
    Bottom,
    Left,
    Right,
}

pub struct DockViewer<'a> {
    pub render_panel: &'a mut dyn FnMut(&mut egui::Ui, PanelId, bool),
    pub pop_out_requests: &'a mut Vec<PanelId>,
    pub close_requests: &'a mut Vec<PanelId>,
    pub panel_rects: &'a mut BTreeMap<PanelId, egui::Rect>,
}

impl<'a> TabViewer for DockViewer<'a> {
    type Tab = PanelId;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::unique(("pede_ef_panel", *tab))
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        let rect = ui.available_rect_before_wrap();
        self.panel_rects.insert(*tab, rect);
        if *tab != PanelId::Canvas && *tab != PanelId::Toolbar {
            ui.horizontal(|ui| {
                ui.strong(tab.title());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::icons::small_icon_button(
                        ui,
                        crate::icons::IconKind::PopOut,
                        "Pop Out",
                        false,
                        ui.visuals().selection.stroke.color,
                        "Detach into connected OS window",
                    )
                    .clicked()
                    {
                        self.pop_out_requests.push(*tab);
                    }
                });
            });
            ui.separator();
        }
        if *tab == PanelId::Canvas {
            (self.render_panel)(ui, *tab, false);
        } else {
            egui::ScrollArea::vertical()
                .id_salt(("dock_panel_scroll", *tab))
                .auto_shrink([false, false])
                .show(ui, |scroll_ui| {
                    (self.render_panel)(scroll_ui, *tab, false);
                });
        }
    }

    fn context_menu(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab, _path: NodePath) {
        if *tab != PanelId::Canvas && ui.button("Pop Out to Native Window").clicked() {
            self.pop_out_requests.push(*tab);
            ui.close();
        }
    }

    fn is_closeable(&self, tab: &Self::Tab) -> bool {
        *tab != PanelId::Canvas
    }

    fn on_close(&mut self, tab: &mut Self::Tab) -> OnCloseResponse {
        if *tab == PanelId::Canvas {
            OnCloseResponse::Ignore
        } else {
            self.close_requests.push(*tab);
            OnCloseResponse::Close
        }
    }

    fn scroll_bars(&self, _tab: &Self::Tab) -> [bool; 2] {
        [false, false]
    }

    fn tab_style_override(&self, tab: &Self::Tab, global_style: &egui_dock::TabStyle) -> Option<egui_dock::TabStyle> {
        if *tab == PanelId::Canvas || *tab == PanelId::Toolbar {
            let mut s = global_style.clone();
            s.tab_body.inner_margin = egui::Margin::ZERO;
            Some(s)
        } else {
            None
        }
    }
}

pub fn show_dock_area(
    ui: &mut egui::Ui,
    layout: &mut WorkspaceLayout,
    render_panel: &mut dyn FnMut(&mut egui::Ui, PanelId, bool),
    panel_rects: &mut BTreeMap<PanelId, egui::Rect>,
) {
    let mut pop_out_requests = Vec::new();
    let mut close_requests = Vec::new();
    let style = Style::from_egui(ui.style().as_ref());

    {
        let mut viewer = DockViewer {
            render_panel,
            pop_out_requests: &mut pop_out_requests,
            close_requests: &mut close_requests,
            panel_rects,
        };
        DockArea::new(&mut layout.dock_state)
            .style(style)
            .show_inside(ui, &mut viewer);
    }

    for p in pop_out_requests {
        layout.pop_out(p);
    }
    for p in close_requests {
        if p == PanelId::Find {
            layout.find_docked_by_user = false;
        }
    }

    // Render popped-out panels as connected native OS windows sharing AppState in the same frame!
    let popped_copy = layout.popped_out.clone();
    let mut dock_back_list = Vec::new();
    let mut close_popout_list = Vec::new();
    for entry in popped_copy {
        let vp_id = egui::ViewportId::from_hash_of(("pede_ef_popout", entry.panel));
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("pede-ef - pdf editor — {}", entry.panel.title()))
            .with_icon(branding::window_icon_data())
            .with_inner_size(entry.size);
        ui.ctx().show_viewport_immediate(vp_id, builder, |vp_ui, _class| {
            if vp_ui.ctx().input(|i| i.viewport().close_requested()) {
                if entry.panel == PanelId::Find {
                    close_popout_list.push(entry.panel);
                } else {
                    dock_back_list.push(entry.panel);
                }
            }
            egui::CentralPanel::default().show(vp_ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(entry.panel.title());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::icons::small_icon_button(
                            ui,
                            crate::icons::IconKind::DockBack,
                            "Dock Back",
                            false,
                            ui.visuals().selection.stroke.color,
                            "Dock back into main window",
                        )
                        .clicked()
                        {
                            dock_back_list.push(entry.panel);
                        }
                    });
                });
                ui.separator();
                if entry.panel == PanelId::Canvas {
                    render_panel(ui, entry.panel, true);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt(("popout_panel_scroll", entry.panel))
                        .auto_shrink([false, false])
                        .show(ui, |scroll_ui| {
                            render_panel(scroll_ui, entry.panel, true);
                        });
                }
            });
        });
    }

    for p in dock_back_list {
        layout.dock_back(p);
    }
    for p in close_popout_list {
        layout.popped_out.retain(|e| e.panel != p);
    }
}
