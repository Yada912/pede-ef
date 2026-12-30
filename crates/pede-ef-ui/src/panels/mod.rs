pub mod clipboard_history;
pub mod codes;
pub mod console_settings;
pub mod find_replace;
pub mod fonts_links_sign_meta;
pub mod formulas;
pub mod guide_about;
pub mod inspector_objects;
pub mod layers;
pub mod mcp_guide;
pub mod measurements;
pub mod pages;
pub mod scanner;
pub mod shortcuts;
pub mod tables;
pub mod toolbar;

use crate::state::AppState;
use eframe::egui;
use pede_ef_plugin_api::PanelId;

pub fn render_panel_contents(ui: &mut egui::Ui, state: &mut AppState, panel: PanelId, is_popout: bool) {
    let bg_rect = ui.clip_rect().intersect(ui.available_rect_before_wrap());
    state.theme.paint_panel_background(ui, panel, bg_rect);
    match panel {
        PanelId::Toolbar => toolbar::show_toolbar(ui, state, is_popout),
        PanelId::Pages => pages::show_pages_panel(ui, state),
        PanelId::Canvas => crate::canvas::show_canvas(ui, state),
        PanelId::Inspector => inspector_objects::show_inspector(ui, state),
        PanelId::Objects => inspector_objects::show_objects_panel(ui, state),
        PanelId::Layers => layers::show_layers_panel(ui, state),
        PanelId::Metadata => fonts_links_sign_meta::show_metadata_panel(ui, state),
        PanelId::Fonts => fonts_links_sign_meta::show_fonts_panel(ui, state),
        PanelId::Links => fonts_links_sign_meta::show_links_panel(ui, state),
        PanelId::Sign => fonts_links_sign_meta::show_sign_panel(ui, state),
        PanelId::Clipboard => clipboard_history::show_clipboard_panel(ui, state),
        PanelId::History => clipboard_history::show_history_panel(ui, state),
        PanelId::Console => console_settings::show_console_panel(ui, state),
        PanelId::Find => find_replace::show_find_replace_panel(ui, state),
        PanelId::Measurements => measurements::show_measurements_panel(ui, state),
        PanelId::Tables => tables::show_tables_panel(ui, state),
        PanelId::Formulas => formulas::show_formulas_panel(ui, state),
        PanelId::Codes => codes::show_codes_panel(ui, state),
        PanelId::Scanner => scanner::show_scanner_panel(ui, state),
        PanelId::Shortcuts => shortcuts::show_shortcuts_panel(ui, state),
        PanelId::Settings => console_settings::show_settings_panel(ui, state),
        PanelId::Mcp => mcp_guide::show_mcp_guide_panel(ui, state),
    }
}
