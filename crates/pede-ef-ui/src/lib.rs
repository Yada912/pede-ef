pub mod app;
pub mod branding;
pub mod canvas;
pub mod icons;
pub mod layout;
pub mod panels;
pub mod presentation;
pub mod print;
pub mod shortcuts;
pub mod state;
pub mod theme;
pub mod watermark;
pub mod webcam;
pub mod widgets;

use app::PedeEfApp;
use eframe::egui;
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub initial_file: Option<PathBuf>,
    pub initial_theme: Option<PathBuf>,
    pub fullscreen: bool,
    pub present: bool,
    pub start_slide: Option<usize>,
}

pub fn run_gui(initial_file: Option<PathBuf>, initial_theme: Option<PathBuf>) -> anyhow::Result<()> {
    run_gui_with_options(LaunchOptions {
        initial_file,
        initial_theme,
        ..Default::default()
    })
}

pub fn run_gui_with_options(opts: LaunchOptions) -> anyhow::Result<()> {
    let start_fullscreen = opts.fullscreen || opts.present || state::read_saved_start_fullscreen();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("pede-ef - pdf editor")
            .with_icon(branding::window_icon_data())
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([840.0, 560.0])
            .with_fullscreen(start_fullscreen),
        ..Default::default()
    };

    eframe::run_native(
        "pede-ef - pdf editor",
        options,
        Box::new(move |_cc| Ok(Box::new(PedeEfApp::new_with_options(&opts)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}
