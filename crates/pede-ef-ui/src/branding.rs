use crate::theme::to_color32;
use eframe::egui;
use pede_ef_plugin_api::{ThemeMode, ThemeSpec};
use std::sync::Arc;

pub const SMALL_LOGOTYPE_PNG: &[u8] = include_bytes!("../../../assets/logotype_small.png");
pub const FULL_LOGO_PNG: &[u8] = include_bytes!("../../../assets/logo_full.png");
pub const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/app_icon.png");

/// Decode the app icon PNG for OS window titlebar / taskbar / pop-out windows.
pub fn window_icon_data() -> Arc<egui::IconData> {
    if let Ok(img) = image::load_from_memory(APP_ICON_PNG) {
        let resized = img.resize_exact(64, 64, image::imageops::FilterType::Lanczos3);
        let rgba = resized.to_rgba8();
        return Arc::new(egui::IconData {
            rgba: rgba.into_raw(),
            width: 64,
            height: 64,
        });
    }
    Arc::new(egui::IconData::default())
}

/// Automatically returns light logo ink on dark themes and inverted dark ink on light themes.
pub fn theme_logo_tint(theme: &ThemeSpec) -> egui::Color32 {
    let bg = to_color32(&theme.colors.panel_bg);
    let lum = (0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32) / 255.0;
    if lum > 0.55 || theme.mode == ThemeMode::Light {
        // Light mode -> invert white SVG to crisp dark ink
        egui::Color32::from_rgb(18, 22, 32)
    } else {
        egui::Color32::from_rgb(245, 247, 250)
    }
}

fn ensure_texture(ctx: &egui::Context, id_key: &'static str, png_bytes: &[u8]) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(id_key);
    if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }
    let img = image::load_from_memory(png_bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba.into_raw());
    let tex = ctx.load_texture(id_key, ci, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Compact square small logotype (`pede-ef small lgotype.svg`), tinted to match dark/light theme.
pub fn show_small_logotype(ui: &mut egui::Ui, theme: &ThemeSpec, size_px: f32) -> egui::Response {
    let tint = theme_logo_tint(theme);
    if let Some(tex) = ensure_texture(ui.ctx(), "pede_ef_small_logotype_tex", SMALL_LOGOTYPE_PNG) {
        ui.add(
            egui::Image::new((tex.id(), egui::vec2(size_px, size_px)))
                .tint(tint)
                .sense(egui::Sense::hover()),
        )
    } else {
        ui.allocate_response(egui::vec2(size_px, size_px), egui::Sense::hover())
    }
}

/// Full horizontal wordmark logo (`PeDe-eF logo.svg`, 3:1 aspect ratio), tinted to match dark/light theme.
pub fn show_full_logo(ui: &mut egui::Ui, theme: &ThemeSpec, height_px: f32) -> egui::Response {
    let tint = theme_logo_tint(theme);
    let size = egui::vec2(height_px * 3.0, height_px);
    if let Some(tex) = ensure_texture(ui.ctx(), "pede_ef_full_logo_tex", FULL_LOGO_PNG) {
        ui.add(
            egui::Image::new((tex.id(), size))
                .tint(tint)
                .sense(egui::Sense::hover()),
        )
    } else {
        ui.allocate_response(size, egui::Sense::hover())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_logo_assets_decode_and_invert_with_theme() {
        for bytes in [SMALL_LOGOTYPE_PNG, FULL_LOGO_PNG, APP_ICON_PNG] {
            let im = image::load_from_memory(bytes).expect("embedded PNG must decode");
            assert!(im.width() >= 128 && im.height() >= 128);
        }

        let dark = ThemeSpec::default_dark();
        let light = ThemeSpec::default_light();
        let dark_tint = theme_logo_tint(&dark);
        let light_tint = theme_logo_tint(&light);
        assert!(dark_tint.r() > 200, "Dark theme needs light logo tint");
        assert!(light_tint.r() < 60, "Light theme needs inverted dark logo tint");
    }
}
