use serde::{Deserialize, Serialize};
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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeMetrics {
    pub rounding: f32,
    pub border_width: f32,
    pub spacing: f32,
    pub toolbar_height: f32,
    pub panel_padding: f32,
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
