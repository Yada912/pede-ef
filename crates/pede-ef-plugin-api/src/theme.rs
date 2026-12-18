use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("failed to read theme file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse theme JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid hex color '{0}': expected #RRGGBB or #RRGGBBAA")]
    InvalidColor(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

pub fn parse_hex_color(s: &str) -> Result<Rgba8, ThemeError> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| ThemeError::InvalidColor(s.to_string()))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| ThemeError::InvalidColor(s.to_string()))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| ThemeError::InvalidColor(s.to_string()))?;
            Ok(Rgba8 { r, g, b, a: 255 })
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| ThemeError::InvalidColor(s.to_string()))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| ThemeError::InvalidColor(s.to_string()))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| ThemeError::InvalidColor(s.to_string()))?;
            let a = u8::from_str_radix(&hex[6..8], 16)
                .map_err(|_| ThemeError::InvalidColor(s.to_string()))?;
            Ok(Rgba8 { r, g, b, a })
        }
        _ => Err(ThemeError::InvalidColor(s.to_string())),
    }
}

fn default_button_rounding() -> f32 {
    4.0
}
fn default_card_rounding() -> f32 {
    6.0
}
fn default_window_rounding() -> f32 {
    6.0
}
fn default_item_spacing_y() -> f32 {
    5.0
}
fn default_section_gap() -> f32 {
    8.0
}
fn default_tab_bar_height() -> f32 {
    24.0
}
fn default_hover_brightness() -> f32 {
    0.16
}
fn default_alpha_one() -> f32 {
    1.0
}
fn default_bg_image_opacity() -> f32 {
    0.22
}
fn default_scrim_opacity() -> f32 {
    0.55
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeColors {
    pub canvas_bg: String,
    pub panel_bg: String,
    pub surface_bg: String,
    pub surface_alt: String,
    pub toolbar_bg: String,
    pub border: String,
    pub border_strong: String,
    pub text_primary: String,
    pub text_muted: String,
    pub accent: String,
    pub accent_hover: String,
    pub selection_fill: String,
    pub selection_stroke: String,
    pub danger: String,
    pub warning: String,
    pub success: String,
    #[serde(default)]
    pub hover_fill: String,
    #[serde(default)]
    pub header_bg: String,
    #[serde(default)]
    pub tab_active_bg: String,
    #[serde(default)]
    pub tab_inactive_bg: String,
    #[serde(default)]
    pub ruler_bg: String,
    #[serde(default)]
    pub ruler_fg: String,
    #[serde(default)]
    pub danger_hover: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeMetrics {
    pub rounding: f32,
    pub border_width: f32,
    pub spacing: f32,
    pub toolbar_height: f32,
    pub panel_padding: f32,
    #[serde(default = "default_button_rounding")]
    pub button_rounding: f32,
    #[serde(default = "default_card_rounding")]
    pub card_rounding: f32,
    #[serde(default = "default_window_rounding")]
    pub window_rounding: f32,
    #[serde(default = "default_item_spacing_y")]
    pub item_spacing_y: f32,
    #[serde(default = "default_section_gap")]
    pub section_gap: f32,
    #[serde(default = "default_tab_bar_height")]
    pub tab_bar_height: f32,
    #[serde(default = "default_hover_brightness")]
    pub hover_brightness: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeOpacity {
    #[serde(default = "default_alpha_one")]
    pub panel_bg_alpha: f32,
    #[serde(default = "default_alpha_one")]
    pub surface_alpha: f32,
    #[serde(default = "default_alpha_one")]
    pub toolbar_alpha: f32,
    #[serde(default = "default_alpha_one")]
    pub window_alpha: f32,
    #[serde(default = "default_alpha_one")]
    pub tab_bar_alpha: f32,
}

impl Default for ThemeOpacity {
    fn default() -> Self {
        Self {
            panel_bg_alpha: 1.0,
            surface_alpha: 1.0,
            toolbar_alpha: 1.0,
            window_alpha: 1.0,
            tab_bar_alpha: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BackgroundFit {
    #[default]
    Cover,
    Contain,
    Tile,
    Stretch,
}

impl BackgroundFit {
    pub fn label(self) -> &'static str {
        match self {
            BackgroundFit::Cover => "Cover",
            BackgroundFit::Contain => "Contain",
            BackgroundFit::Tile => "Tile",
            BackgroundFit::Stretch => "Stretch",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeBackgrounds {
    #[serde(default)]
    pub global_panel_image: Option<String>,
    #[serde(default)]
    pub canvas_image: Option<String>,
    #[serde(default)]
    pub per_panel_images: BTreeMap<String, String>,
    #[serde(default = "default_bg_image_opacity")]
    pub image_opacity: f32,
    #[serde(default = "default_scrim_opacity")]
    pub scrim_opacity: f32,
    #[serde(default)]
    pub fit: BackgroundFit,
}

impl Default for ThemeBackgrounds {
    fn default() -> Self {
        Self {
            global_panel_image: None,
            canvas_image: None,
            per_panel_images: BTreeMap::new(),
            image_opacity: 0.22,
            scrim_opacity: 0.55,
            fit: BackgroundFit::Cover,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeTypography {
    pub ui_font_family: String,
    pub mono_font_family: String,
    pub ui_font_size: f32,
    pub mono_font_size: f32,
    pub custom_font_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeZoom {
    pub default_zoom: f32,
    pub min_zoom: f32,
    pub max_zoom: f32,
    pub step_factor: f32,
    pub wheel_sensitivity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeSpec {
    pub name: String,
    pub mode: ThemeMode,
    pub colors: ThemeColors,
    pub metrics: ThemeMetrics,
    pub typography: ThemeTypography,
    pub zoom: ThemeZoom,
    #[serde(default)]
    pub opacity: ThemeOpacity,
    #[serde(default)]
    pub backgrounds: ThemeBackgrounds,
}

impl ThemeSpec {
    pub fn load_from_file(path: &Path) -> Result<Self, ThemeError> {
        let raw = std::fs::read_to_string(path)?;
        let spec: Self = serde_json::from_str(&raw)?;
        spec.validate()?;
        Ok(spec)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), ThemeError> {
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ThemeError> {
        for color in [
            &self.colors.canvas_bg,
            &self.colors.panel_bg,
            &self.colors.surface_bg,
            &self.colors.surface_alt,
            &self.colors.toolbar_bg,
            &self.colors.border,
            &self.colors.border_strong,
            &self.colors.text_primary,
            &self.colors.text_muted,
            &self.colors.accent,
            &self.colors.accent_hover,
            &self.colors.selection_fill,
            &self.colors.selection_stroke,
            &self.colors.danger,
            &self.colors.warning,
            &self.colors.success,
        ] {
            parse_hex_color(color)?;
        }
        for opt in [
            &self.colors.hover_fill,
            &self.colors.header_bg,
            &self.colors.tab_active_bg,
            &self.colors.tab_inactive_bg,
            &self.colors.ruler_bg,
            &self.colors.ruler_fg,
            &self.colors.danger_hover,
        ] {
            if !opt.trim().is_empty() {
                parse_hex_color(opt)?;
            }
        }
        Ok(())
    }

    pub fn default_dark() -> Self {
        serde_json::from_str(include_str!("../../../themes/dark.json"))
            .expect("embedded dark.json must be valid")
    }

    pub fn default_light() -> Self {
        serde_json::from_str(include_str!("../../../themes/light.json"))
            .expect("embedded light.json must be valid")
    }
}
