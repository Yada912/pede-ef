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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PanelOpenTarget {
    #[default]
    DefaultDock,
    PopOutWindow,
    DockLeft,
    DockRight,
    DockTop,
    DockBottom,
    DockCenter,
}

impl PanelOpenTarget {
    pub fn short_label(self) -> &'static str {
        match self {
            PanelOpenTarget::DefaultDock => "Auto",
            PanelOpenTarget::PopOutWindow => "Win",
            PanelOpenTarget::DockLeft => "L",
            PanelOpenTarget::DockRight => "R",
            PanelOpenTarget::DockTop => "T",
            PanelOpenTarget::DockBottom => "B",
            PanelOpenTarget::DockCenter => "C",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PanelOpenTarget::DefaultDock => "Default Dock",
            PanelOpenTarget::PopOutWindow => "Pop-Out Window",
            PanelOpenTarget::DockLeft => "Left Dock",
            PanelOpenTarget::DockRight => "Right Dock",
            PanelOpenTarget::DockTop => "Top Dock",
            PanelOpenTarget::DockBottom => "Bottom Dock",
            PanelOpenTarget::DockCenter => "Center (with Canvas)",
        }
    }

    pub fn all() -> &'static [PanelOpenTarget] {
        &[
            PanelOpenTarget::DefaultDock,
            PanelOpenTarget::PopOutWindow,
            PanelOpenTarget::DockLeft,
            PanelOpenTarget::DockRight,
            PanelOpenTarget::DockTop,
            PanelOpenTarget::DockBottom,
            PanelOpenTarget::DockCenter,
        ]
    }

    /// Explicit placement options selectable in the View / Panels menu.
    pub fn placement_buttons() -> &'static [PanelOpenTarget] {
        &[
            PanelOpenTarget::DockLeft,
            PanelOpenTarget::DockRight,
            PanelOpenTarget::DockTop,
            PanelOpenTarget::DockBottom,
            PanelOpenTarget::DockCenter,
            PanelOpenTarget::PopOutWindow,
        ]
    }
}

pub fn default_dock_target_for(panel: PanelId) -> PanelOpenTarget {
    match panel {
        PanelId::Toolbar => PanelOpenTarget::DockTop,
        PanelId::Pages | PanelId::Layers => PanelOpenTarget::DockLeft,
        PanelId::Console | PanelId::Mcp => PanelOpenTarget::DockBottom,
        PanelId::Find | PanelId::Codes | PanelId::Scanner => PanelOpenTarget::PopOutWindow,
        PanelId::Canvas => PanelOpenTarget::DockCenter,
        _ => PanelOpenTarget::DockRight,
    }
}

pub fn default_popout_size(panel: PanelId) -> [f32; 2] {
    match panel {
        PanelId::Toolbar => [540.0, 82.0],
        PanelId::Console => [680.0, 260.0],
        PanelId::Find => [440.0, 440.0],
        PanelId::Codes => [460.0, 560.0],
        PanelId::Scanner => [560.0, 700.0],
        PanelId::Tables => [640.0, 480.0],
        PanelId::Formulas => [520.0, 460.0],
        PanelId::Shortcuts => [540.0, 520.0],
        _ => [370.0, 560.0],
    }
}

pub fn predict_target_rect(
    dock_area_rect: egui::Rect,
    panel: PanelId,
    target: PanelOpenTarget,
    panel_rects: &BTreeMap<PanelId, egui::Rect>,
) -> egui::Rect {
    let base = if dock_area_rect.width() > 20.0 && dock_area_rect.height() > 20.0 {
        dock_area_rect
    } else {
        egui::Rect::from_min_size(egui::pos2(0.0, 40.0), egui::vec2(1280.0, 760.0))
    };
    let resolved = if target == PanelOpenTarget::DefaultDock {
        default_dock_target_for(panel)
    } else {
        target
    };
    match resolved {
        PanelOpenTarget::DockLeft | PanelOpenTarget::DefaultDock => {
            let w = (base.width() * 0.22).clamp(180.0, 360.0);
            egui::Rect::from_min_max(base.left_top(), egui::pos2(base.left() + w, base.bottom()))
        }
        PanelOpenTarget::DockRight => {
            let w = (base.width() * 0.25).clamp(220.0, 420.0);
            egui::Rect::from_min_max(egui::pos2(base.right() - w, base.top()), base.right_bottom())
        }
        PanelOpenTarget::DockTop => {
            let frac = if panel == PanelId::Toolbar { 0.09 } else { 0.15 };
            let h = (base.height() * frac).clamp(64.0, 180.0);
            egui::Rect::from_min_max(base.left_top(), egui::pos2(base.right(), base.top() + h))
        }
        PanelOpenTarget::DockBottom => {
            let h = (base.height() * 0.24).clamp(130.0, 280.0);
            egui::Rect::from_min_max(egui::pos2(base.left(), base.bottom() - h), base.right_bottom())
        }
        PanelOpenTarget::DockCenter => panel_rects
            .get(&PanelId::Canvas)
            .copied()
            .unwrap_or_else(|| base.shrink2(egui::vec2(base.width() * 0.18, base.height() * 0.12))),
        PanelOpenTarget::PopOutWindow => {
            let [pw, ph] = default_popout_size(panel);
            let max_area = base.shrink(24.0);
            let w = pw.min(max_area.width().max(180.0));
            let h = ph.min(max_area.height().max(140.0));
            egui::Rect::from_center_size(base.center(), egui::vec2(w, h))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutAction {
    FocusOrOpen(PanelId),
    OpenWithTarget(PanelId, PanelOpenTarget),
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
            .split_above(center, 0.085, vec![PanelId::Toolbar]);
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
        let default_size = default_popout_size(panel);
        self.popped_out.push(PoppedPanelState {
            panel,
            size: default_size,
        });
    }

    pub fn dock_leaf_rect_for(
        &self,
        panel: PanelId,
        panel_rects: &BTreeMap<PanelId, egui::Rect>,
    ) -> Option<(egui::Rect, Option<PanelId>)> {
        if let Some(&r) = panel_rects.get(&panel) {
            return Some((r, None));
        }
        let tp = self.dock_state.find_tab(&panel)?;
        if let egui_dock::Node::Leaf(leaf) = &self.dock_state[tp.surface][tp.node] {
            for &sib in &leaf.tabs {
                if sib != panel {
                    if let Some(&r) = panel_rects.get(&sib) {
                        return Some((r, Some(sib)));
                    }
                }
            }
            if leaf.rect.width() > 4.0 && leaf.rect.height() > 4.0 {
                let sib = leaf.tabs.iter().copied().find(|&t| t != panel);
                return Some((leaf.rect, sib));
            }
        }
        None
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

    pub fn dock_panel_to_target(&mut self, panel: PanelId, target: PanelOpenTarget) {
        if panel == PanelId::Canvas {
            return;
        }
        let resolved = if target == PanelOpenTarget::DefaultDock {
            default_dock_target_for(panel)
        } else {
            target
        };
        match resolved {
            PanelOpenTarget::PopOutWindow => {
                self.pop_out(panel);
            }
            PanelOpenTarget::DockLeft
            | PanelOpenTarget::DockRight
            | PanelOpenTarget::DockTop
            | PanelOpenTarget::DockBottom
            | PanelOpenTarget::DockCenter
            | PanelOpenTarget::DefaultDock => {
                self.popped_out.retain(|p| p.panel != panel);
                if panel == PanelId::Find {
                    self.find_docked_by_user = true;
                }
                if let Some(tp) = self.dock_state.find_tab(&panel) {
                    self.dock_state.remove_tab(tp);
                }
                if resolved == PanelOpenTarget::DockCenter {
                    if let Some(tab_path) = self.dock_state.find_tab(&PanelId::Canvas) {
                        self.dock_state.main_surface_mut()[tab_path.node].append_tab(panel);
                        if let Some(tp) = self.dock_state.find_tab(&panel) {
                            let _ = self.dock_state.set_active_tab(tp);
                        }
                    } else {
                        self.dock_state.push_to_focused_leaf(panel);
                    }
                    return;
                }
                let surface = self.dock_state.main_surface_mut();
                match resolved {
                    PanelOpenTarget::DockLeft => {
                        surface.split_left(NodeIndex::root(), 0.22, vec![panel]);
                    }
                    PanelOpenTarget::DockRight | PanelOpenTarget::DefaultDock => {
                        surface.split_right(NodeIndex::root(), 0.75, vec![panel]);
                    }
                    PanelOpenTarget::DockTop => {
                        let frac = if panel == PanelId::Toolbar { 0.085 } else { 0.14 };
                        surface.split_above(NodeIndex::root(), frac, vec![panel]);
                    }
                    PanelOpenTarget::DockBottom => {
                        surface.split_below(NodeIndex::root(), 0.76, vec![panel]);
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn open_panel_with_target(&mut self, panel: PanelId, target: PanelOpenTarget) {
        if target == PanelOpenTarget::PopOutWindow {
            self.pop_out(panel);
        } else if self.is_visible(panel) {
            if self.is_popped_out(panel) && target != PanelOpenTarget::DefaultDock {
                self.dock_panel_to_target(panel, target);
            } else {
                self.focus_or_open(panel);
            }
        } else {
            self.dock_panel_to_target(panel, target);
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
            LayoutAction::OpenWithTarget(p, t) => self.open_panel_with_target(p, t),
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
    spec: &pede_ef_plugin_api::ThemeSpec,
    render_panel: &mut dyn FnMut(&mut egui::Ui, PanelId, bool),
    panel_rects: &mut BTreeMap<PanelId, egui::Rect>,
) {
    let mut pop_out_requests = Vec::new();
    let mut close_requests = Vec::new();
    let mut style = Style::from_egui(ui.style().as_ref());
    let danger_col = crate::theme::to_color32(&spec.colors.danger);
    let danger_hover = crate::theme::optional_color32(&spec.colors.danger_hover, danger_col);
    style.buttons.close_tab_active_color = danger_hover;
    style.buttons.close_tab_bg_fill = danger_col.linear_multiply(0.22);
    style.buttons.close_all_tabs_active_color = danger_hover;
    style.buttons.close_all_tabs_bg_fill = danger_col.linear_multiply(0.22);
    let tab_bar_bg = crate::theme::color_with_alpha(
        crate::theme::optional_color32(
            &spec.colors.tab_inactive_bg,
            crate::theme::to_color32(&spec.colors.toolbar_bg),
        ),
        spec.opacity.tab_bar_alpha,
    );
    style.tab_bar.bg_fill = tab_bar_bg;
    style.tab_bar.height = spec.metrics.tab_bar_height.clamp(18.0, 34.0);
    style.tab.tab_body.bg_fill = crate::theme::color_with_alpha(
        crate::theme::to_color32(&spec.colors.panel_bg),
        spec.opacity.panel_bg_alpha,
    );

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
                if matches!(entry.panel, PanelId::Find | PanelId::Codes | PanelId::Scanner) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_panel_with_target_supports_popout_and_edge_docking() {
        let mut l = WorkspaceLayout::preset_default();
        l.open_panel_with_target(PanelId::Codes, PanelOpenTarget::PopOutWindow);
        assert!(l.is_popped_out(PanelId::Codes));
        assert!(l.is_visible(PanelId::Codes));

        l.open_panel_with_target(PanelId::Tables, PanelOpenTarget::DockBottom);
        assert!(!l.is_popped_out(PanelId::Tables));
        assert!(l.is_visible(PanelId::Tables));

        assert_eq!(default_dock_target_for(PanelId::Pages), PanelOpenTarget::DockLeft);
        assert_eq!(default_dock_target_for(PanelId::Console), PanelOpenTarget::DockBottom);
        assert_eq!(default_dock_target_for(PanelId::Codes), PanelOpenTarget::PopOutWindow);
        assert_eq!(default_dock_target_for(PanelId::Scanner), PanelOpenTarget::PopOutWindow);

        let area = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
        let rects = BTreeMap::new();
        let left_r = predict_target_rect(area, PanelId::Tables, PanelOpenTarget::DockLeft, &rects);
        let right_r = predict_target_rect(area, PanelId::Tables, PanelOpenTarget::DockRight, &rects);
        assert!(left_r.left() < right_r.left());

        l.dock_panel_to_target(PanelId::Tables, PanelOpenTarget::PopOutWindow);
        assert!(l.is_popped_out(PanelId::Tables));
        l.dock_panel_to_target(PanelId::Tables, PanelOpenTarget::DockLeft);
        assert!(!l.is_popped_out(PanelId::Tables));
        assert!(l.dock_state.find_tab(&PanelId::Tables).is_some());
    }
}
