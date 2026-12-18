pub mod app;
pub mod branding;
pub mod canvas;
pub mod icons;
pub mod layout;
pub mod panels;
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

pub fn run_gui(initial_file: Option<PathBuf>, initial_theme: Option<PathBuf>) -> anyhow::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("pede-ef - pdf editor")
            .with_icon(branding::window_icon_data())
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([840.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "pede-ef - pdf editor",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(PedeEfApp::new(
                initial_file.as_deref(),
                initial_theme.as_deref(),
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}
