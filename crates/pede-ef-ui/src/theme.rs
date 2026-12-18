use eframe::egui;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use pede_ef_plugin_api::{parse_hex_color, BackgroundFit, LoadedMod, PanelId, ThemeMode, ThemeSpec};
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub fn color_with_alpha(c: egui::Color32, mult: f32) -> egui::Color32 {
    let m = mult.clamp(0.05, 1.0);
    let a = ((c.a() as f32) * m).round().clamp(0.0, 255.0) as u8;
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn optional_color32(hex: &str, fallback: egui::Color32) -> egui::Color32 {
    if hex.trim().is_empty() {
        fallback
    } else if let Ok(c) = parse_hex_color(hex) {
        egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
    } else {
        fallback
    }
}

pub fn portable_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("themes").is_dir()
                || dir.join("mods").is_dir()
                || dir.join("pdfium.dll").is_file()
                || dir.join("workspace_layout.json").is_file()
            {
                return dir.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

pub fn to_color32(hex: &str) -> egui::Color32 {
    if let Ok(c) = parse_hex_color(hex) {
        egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
    } else {
        egui::Color32::MAGENTA
    }
}

#[derive(Debug, Clone)]
pub struct SystemFontStyle {
    pub face_id: fontdb::ID,
    pub family: String,
    pub style_label: String,
    pub weight: u16,
    pub italic: bool,
    pub monospace: bool,
}

pub struct ThemeManager {
    pub active: ThemeSpec,
    pub active_path: Option<PathBuf>,
    pub available_themes: BTreeMap<String, PathBuf>,
    pub system_font_families: Vec<String>,
    pub system_font_styles: BTreeMap<String, Vec<SystemFontStyle>>,
    font_db: fontdb::Database,
    _watcher: Option<RecommendedWatcher>,
    watch_rx: Option<Receiver<PathBuf>>,
    last_applied_font_key: String,
    last_applied_style_hash: u64,
    pub bg_textures: HashMap<String, Option<egui::TextureHandle>>,
}

impl ThemeManager {
    pub fn new(initial_theme_path: Option<&Path>, mods: &[LoadedMod]) -> Self {
        let mut font_db = fontdb::Database::new();
        font_db.load_system_fonts();
        let mut families: Vec<String> = font_db
            .faces()
            .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
            .collect();
        families.sort();
        families.dedup();
        let mut system_font_styles: BTreeMap<String, Vec<SystemFontStyle>> = BTreeMap::new();
        for face in font_db.faces() {
            let Some((fam, _)) = face.families.first() else {
                continue;
            };
            let italic = matches!(
                face.style,
                fontdb::Style::Italic | fontdb::Style::Oblique
            );
            let weight = face.weight.0;
            let weight_name = match weight {
                0..=249 => "Thin",
                250..=349 => "Light",
                350..=449 => "Regular",
                450..=549 => "Medium",
                550..=649 => "SemiBold",
                650..=749 => "Bold",
                750..=849 => "ExtraBold",
                _ => "Black",
            };
            let style_label = if italic && matches!(face.style, fontdb::Style::Oblique) {
                format!("{weight_name} Oblique")
            } else if italic {
                if weight_name == "Regular" {
                    "Italic".to_string()
                } else {
                    format!("{weight_name} Italic")
                }
            } else {
                weight_name.to_string()
            };
            let entry = system_font_styles.entry(fam.clone()).or_default();
            if !entry.iter().any(|s| s.style_label == style_label) {
                entry.push(SystemFontStyle {
                    face_id: face.id,
                    family: fam.clone(),
                    style_label,
                    weight,
                    italic,
                    monospace: face.monospaced,
                });
            }
        }
        for styles in system_font_styles.values_mut() {
            styles.sort_by_key(|s| (s.weight, s.italic));
        }

        let themes_dir = {
            let p = portable_root().join("themes");
            if p.is_dir() {
                p
            } else {
                PathBuf::from("themes")
            }
        };

        let mut available_themes = BTreeMap::new();
        available_themes.insert("Studio Dark (Built-in)".into(), themes_dir.join("dark.json"));
        available_themes.insert("Drafting Light (Built-in)".into(), themes_dir.join("light.json"));
        scan_theme_dir(&themes_dir, &mut available_themes);
        for m in mods {
            for tp in &m.resolved_themes {
                let label = format!(
                    "{} ({})",
                    tp.file_stem().and_then(|s| s.to_str()).unwrap_or("theme"),
                    m.manifest.id
                );
                available_themes.insert(label, tp.clone());
            }
        }

        let dark_default = themes_dir.join("dark.json");
        let (active, active_path) = if let Some(p) = initial_theme_path {
            match ThemeSpec::load_from_file(p) {
                Ok(t) => (t, Some(p.to_path_buf())),
                Err(_) => (ThemeSpec::default_dark(), None),
            }
        } else if dark_default.is_file() {
            match ThemeSpec::load_from_file(&dark_default) {
                Ok(t) => (t, Some(dark_default)),
                Err(_) => (ThemeSpec::default_dark(), None),
            }
        } else {
            (ThemeSpec::default_dark(), None)
        };

        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    if p.extension().is_some_and(|e| e == "json") {
                        let _ = tx.send(p);
                    }
                }
            }
        })
        .ok();
        if let Some(w) = &mut watcher {
            if themes_dir.is_dir() {
                let _ = w.watch(&themes_dir, RecursiveMode::NonRecursive);
            }
        }

        Self {
            active,
            active_path,
            available_themes,
            system_font_families: families,
            system_font_styles,
            font_db,
            _watcher: watcher,
            watch_rx: Some(rx),
            last_applied_font_key: String::new(),
            last_applied_style_hash: 0,
            bg_textures: HashMap::new(),
        }
    }

    pub fn refresh_available_themes(&mut self, mods: &[LoadedMod]) {
        let themes_dir = {
            let p = portable_root().join("themes");
            if p.is_dir() {
                p
            } else {
                PathBuf::from("themes")
            }
        };
        let mut avail = BTreeMap::new();
        avail.insert("Studio Dark (Built-in)".into(), themes_dir.join("dark.json"));
        avail.insert("Drafting Light (Built-in)".into(), themes_dir.join("light.json"));
        scan_theme_dir(&themes_dir, &mut avail);
        for m in mods {
            for tp in &m.resolved_themes {
                let label = format!(
                    "{} ({})",
                    tp.file_stem().and_then(|s| s.to_str()).unwrap_or("theme"),
                    m.manifest.id
                );
                avail.insert(label, tp.clone());
            }
        }
        self.available_themes = avail;
    }

    pub fn clear_bg_texture_cache(&mut self) {
        self.bg_textures.clear();
    }

    fn get_or_load_bg_texture(
        &mut self,
        ctx: &egui::Context,
        path_str: &str,
    ) -> Option<egui::TextureHandle> {
        if path_str.trim().is_empty() {
            return None;
        }
        if let Some(cached) = self.bg_textures.get(path_str) {
            return cached.clone();
        }
        let resolved = {
            let p = PathBuf::from(path_str);
            if p.is_absolute() {
                p
            } else {
                portable_root().join(path_str)
            }
        };
        let loaded = std::fs::read(&resolved)
            .ok()
            .and_then(|b| image::load_from_memory(&b).ok())
            .map(|dyn_img| {
                let rgba = dyn_img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                ctx.load_texture(
                    format!("theme_bg_{}", path_str),
                    ci,
                    egui::TextureOptions::LINEAR,
                )
            });
        self.bg_textures.insert(path_str.to_string(), loaded.clone());
        loaded
    }

    /// Paints an optional global, canvas, or per-panel background texture + readability scrim behind a panel.
    pub fn paint_panel_background(
        &mut self,
        ui: &egui::Ui,
        panel: PanelId,
        rect: egui::Rect,
    ) {
        if !rect.is_positive() {
            return;
        }
        let key_name = format!("{panel:?}");
        let img_path = self
            .active
            .backgrounds
            .per_panel_images
            .get(&key_name)
            .cloned()
            .or_else(|| {
                if panel == PanelId::Canvas {
                    self.active.backgrounds.canvas_image.clone()
                } else {
                    None
                }
            })
            .or_else(|| self.active.backgrounds.global_panel_image.clone());

        let Some(path_str) = img_path else {
            return;
        };
        let Some(tex) = self.get_or_load_bg_texture(ui.ctx(), &path_str) else {
            return;
        };

        let img_alpha = (self.active.backgrounds.image_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        if img_alpha == 0 {
            return;
        }
        let tint = egui::Color32::from_rgba_unmultiplied(255, 255, 255, img_alpha);
        let painter = ui.painter_at(rect);
        let tsz = tex.resolution_vec2().max(egui::vec2(1.0, 1.0));
        let fit = self.active.backgrounds.fit;

        match fit {
            BackgroundFit::Stretch => {
                painter.image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    tint,
                );
            }
            BackgroundFit::Contain => {
                let scale = (rect.width() / tsz.x).min(rect.height() / tsz.y);
                let dst = egui::Rect::from_center_size(rect.center(), tsz * scale);
                painter.image(
                    tex.id(),
                    dst,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    tint,
                );
            }
            BackgroundFit::Cover => {
                let aspect_dst = rect.width() / rect.height().max(1.0);
                let aspect_src = tsz.x / tsz.y;
                let (u0, v0, u1, v1) = if aspect_dst > aspect_src {
                    let h_frac = (aspect_src / aspect_dst).clamp(0.05, 1.0);
                    let pad = (1.0 - h_frac) * 0.5;
                    (0.0, pad, 1.0, 1.0 - pad)
                } else {
                    let w_frac = (aspect_dst / aspect_src).clamp(0.05, 1.0);
                    let pad = (1.0 - w_frac) * 0.5;
                    (pad, 0.0, 1.0 - pad, 1.0)
                };
                painter.image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                    tint,
                );
            }
            BackgroundFit::Tile => {
                let tw = tsz.x.max(16.0);
                let th = tsz.y.max(16.0);
                let cols = (rect.width() / tw).ceil() as i32;
                let rows = (rect.height() / th).ceil() as i32;
                for r in 0..rows.min(16) {
                    for c in 0..cols.min(16) {
                        let min = egui::pos2(rect.left() + c as f32 * tw, rect.top() + r as f32 * th);
                        let tile_r = egui::Rect::from_min_size(min, egui::vec2(tw, th));
                        painter.image(
                            tex.id(),
                            tile_r,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            tint,
                        );
                    }
                }
            }
        }

        let scrim_a = self.active.backgrounds.scrim_opacity.clamp(0.0, 0.96);
        if scrim_a > 0.01 {
            let base_bg = to_color32(&self.active.colors.panel_bg);
            painter.rect_filled(rect, 0.0, color_with_alpha(base_bg, scrim_a));
        }
    }

    pub fn poll_hot_reload(&mut self) -> bool {
        let Some(rx) = &self.watch_rx else {
            return false;
        };
        let mut reloaded = false;
        while let Ok(changed_path) = rx.try_recv() {
            let matches = self
                .active_path
                .as_ref()
                .is_some_and(|p| p.file_name() == changed_path.file_name());
            if matches {
                if let Ok(t) = ThemeSpec::load_from_file(&changed_path) {
                    self.active = t;
                    reloaded = true;
                }
            }
        }
        reloaded
    }

    pub fn apply_to_egui(&mut self, ctx: &egui::Context) {
        let style_hash = self.compute_style_hash();
        if style_hash == self.last_applied_style_hash && self.last_applied_style_hash != 0 {
            return;
        }
        self.last_applied_style_hash = style_hash;

        let t = &self.active;
        let mut visuals = match t.mode {
            ThemeMode::Dark => egui::Visuals::dark(),
            ThemeMode::Light => egui::Visuals::light(),
        };

        let bg_panel = color_with_alpha(to_color32(&t.colors.panel_bg), t.opacity.panel_bg_alpha);
        let bg_window = color_with_alpha(to_color32(&t.colors.panel_bg), t.opacity.window_alpha);
        let bg_surface = color_with_alpha(to_color32(&t.colors.surface_bg), t.opacity.surface_alpha);
        let bg_alt = color_with_alpha(to_color32(&t.colors.surface_alt), t.opacity.surface_alpha);
        let hover_bg = optional_color32(&t.colors.hover_fill, bg_alt);
        let border = to_color32(&t.colors.border);
        let border_strong = to_color32(&t.colors.border_strong);
        let text_primary = to_color32(&t.colors.text_primary);
        let accent = to_color32(&t.colors.accent);
        let accent_hover = to_color32(&t.colors.accent_hover);
        let sel_fill = to_color32(&t.colors.selection_fill);
        let sel_stroke = to_color32(&t.colors.selection_stroke);
        let danger = to_color32(&t.colors.danger);
        let rounding = t.metrics.rounding.clamp(0.0, 14.0) as u8;
        let btn_rounding = t.metrics.button_rounding.clamp(0.0, 14.0) as u8;
        let win_rounding = t.metrics.window_rounding.clamp(0.0, 16.0) as u8;
        let bw = t.metrics.border_width.clamp(0.5, 3.0);

        visuals.panel_fill = bg_panel;
        visuals.window_fill = bg_window;
        visuals.extreme_bg_color = to_color32(&t.colors.canvas_bg);
        visuals.faint_bg_color = bg_alt;
        visuals.override_text_color = Some(text_primary);
        visuals.error_fg_color = danger;
        visuals.warn_fg_color = to_color32(&t.colors.warning);
        visuals.window_corner_radius = egui::CornerRadius::same(win_rounding);
        visuals.window_stroke = egui::Stroke::new(bw, border_strong);
        visuals.selection.bg_fill = sel_fill;
        visuals.selection.stroke = egui::Stroke::new(1.0, sel_stroke);

        visuals.widgets.noninteractive.bg_fill = bg_surface;
        visuals.widgets.noninteractive.weak_bg_fill = bg_panel;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(bw, border);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, text_primary);
        visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(rounding);

        visuals.widgets.inactive.bg_fill = bg_surface;
        visuals.widgets.inactive.weak_bg_fill = bg_alt;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(bw, border);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, text_primary);
        visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(btn_rounding);

        visuals.widgets.hovered.bg_fill = hover_bg;
        visuals.widgets.hovered.weak_bg_fill = hover_bg;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(bw, accent_hover);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, text_primary);
        visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(btn_rounding);

        visuals.widgets.active.bg_fill = accent;
        visuals.widgets.active.weak_bg_fill = accent;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(bw, accent_hover);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        visuals.widgets.active.corner_radius = egui::CornerRadius::same(btn_rounding);

        visuals.widgets.open.bg_fill = bg_alt;
        visuals.widgets.open.bg_stroke = egui::Stroke::new(bw, border_strong);
        visuals.widgets.open.corner_radius = egui::CornerRadius::same(btn_rounding);

        ctx.set_visuals(visuals);

        let mut style = (*ctx.global_style()).clone();
        style.spacing.item_spacing = egui::vec2(t.metrics.spacing, t.metrics.item_spacing_y.max(2.0));
        style.spacing.window_margin = egui::Margin::same(t.metrics.panel_padding as i8);
        let ui_sz = t.typography.ui_font_size.clamp(9.0, 28.0);
        let mono_sz = t.typography.mono_font_size.clamp(9.0, 26.0);
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::proportional(ui_sz),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::proportional(ui_sz),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::proportional((ui_sz - 2.0).max(8.0)),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::proportional(ui_sz + 3.0),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::monospace(mono_sz),
        );
        ctx.set_global_style(style);

        let font_key = format!(
            "{}|{}|{}",
            t.typography.ui_font_family,
            t.typography.mono_font_family,
            t.typography.custom_font_path.as_deref().unwrap_or("")
        );
        if font_key != self.last_applied_font_key {
            self.last_applied_font_key = font_key;
            self.apply_font_definitions(ctx);
        }
    }

    fn compute_style_hash(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let t = &self.active;
        (t.mode == ThemeMode::Dark).hash(&mut h);
        t.colors.panel_bg.hash(&mut h);
        t.colors.surface_bg.hash(&mut h);
        t.colors.surface_alt.hash(&mut h);
        t.colors.toolbar_bg.hash(&mut h);
        t.colors.canvas_bg.hash(&mut h);
        t.colors.border.hash(&mut h);
        t.colors.border_strong.hash(&mut h);
        t.colors.text_primary.hash(&mut h);
        t.colors.text_muted.hash(&mut h);
        t.colors.accent.hash(&mut h);
        t.colors.accent_hover.hash(&mut h);
        t.colors.selection_fill.hash(&mut h);
        t.colors.selection_stroke.hash(&mut h);
        t.colors.danger.hash(&mut h);
        t.colors.warning.hash(&mut h);
        t.colors.success.hash(&mut h);
        t.colors.hover_fill.hash(&mut h);
        t.colors.header_bg.hash(&mut h);
        t.colors.tab_active_bg.hash(&mut h);
        t.colors.tab_inactive_bg.hash(&mut h);
        t.colors.danger_hover.hash(&mut h);
        t.metrics.rounding.to_bits().hash(&mut h);
        t.metrics.button_rounding.to_bits().hash(&mut h);
        t.metrics.card_rounding.to_bits().hash(&mut h);
        t.metrics.window_rounding.to_bits().hash(&mut h);
        t.metrics.border_width.to_bits().hash(&mut h);
        t.metrics.spacing.to_bits().hash(&mut h);
        t.metrics.item_spacing_y.to_bits().hash(&mut h);
        t.metrics.panel_padding.to_bits().hash(&mut h);
        t.opacity.panel_bg_alpha.to_bits().hash(&mut h);
        t.opacity.surface_alpha.to_bits().hash(&mut h);
        t.opacity.toolbar_alpha.to_bits().hash(&mut h);
        t.opacity.window_alpha.to_bits().hash(&mut h);
        t.opacity.tab_bar_alpha.to_bits().hash(&mut h);
        t.typography.ui_font_family.hash(&mut h);
        t.typography.mono_font_family.hash(&mut h);
        t.typography.ui_font_size.to_bits().hash(&mut h);
        t.typography.mono_font_size.to_bits().hash(&mut h);
        t.typography.custom_font_path.hash(&mut h);
        h.finish()
    }

    fn apply_font_definitions(&self, ctx: &egui::Context) {
        let mut defs = egui::FontDefinitions::default();
        let ui_bytes = self
            .active
            .typography
            .custom_font_path
            .as_deref()
            .and_then(|p| std::fs::read(p).ok())
            .or_else(|| self.load_family_bytes(&self.active.typography.ui_font_family, false, false));

        if let Some(bytes) = ui_bytes {
            defs.font_data.insert(
                "custom_ui".into(),
                egui::FontData::from_owned(bytes).into(),
            );
            if let Some(list) = defs.families.get_mut(&egui::FontFamily::Proportional) {
                list.insert(0, "custom_ui".into());
            }
        }

        if let Some(mono_bytes) = self.load_family_bytes(&self.active.typography.mono_font_family, false, false) {
            defs.font_data.insert(
                "custom_mono".into(),
                egui::FontData::from_owned(mono_bytes).into(),
            );
            if let Some(list) = defs.families.get_mut(&egui::FontFamily::Monospace) {
                list.insert(0, "custom_mono".into());
            }
        }
        ctx.set_fonts(defs);
    }

    pub fn load_family_bytes(&self, family: &str, bold: bool, italic: bool) -> Option<Vec<u8>> {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
            style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
            ..Default::default()
        };
        let face_id = self.font_db.query(&query).or_else(|| {
            let fallback = fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                ..Default::default()
            };
            self.font_db.query(&fallback)
        })?;
        let mut bytes_out = None;
        self.font_db.with_face_data(face_id, |data, _idx| {
            bytes_out = Some(data.to_vec());
        });
        bytes_out
    }
}

fn scan_theme_dir(dir: &Path, out: &mut BTreeMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().is_some_and(|e| e == "json") {
            let label = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("custom")
                .to_string();
            out.entry(label).or_insert(p);
        }
    }
}

impl ThemeManager {
    pub fn load_face_bytes(&self, face_id: fontdb::ID) -> Option<Vec<u8>> {
        let mut out = None;
        self.font_db.with_face_data(face_id, |data, _| {
            out = Some(data.to_vec());
        });
        out
    }

    pub fn face_codepoints(&self, face_id: fontdb::ID) -> Vec<char> {
        let mut out = Vec::new();
        self.font_db.with_face_data(face_id, |data, face_index| {
            out = extract_sfnt_codepoints(data, face_index);
        });
        out
    }
}

/// Extract supported Unicode codepoints from a TTF/OTF/TTC font binary by reading its SFNT `cmap`.
pub fn extract_sfnt_codepoints(data: &[u8], face_index: u32) -> Vec<char> {
    fn be16(b: &[u8], off: usize) -> Option<u16> {
        b.get(off..off + 2).map(|s| u16::from_be_bytes([s[0], s[1]]))
    }
    fn be32(b: &[u8], off: usize) -> Option<u32> {
        b.get(off..off + 4)
            .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    let sfnt_offset = if data.get(0..4) == Some(b"ttcf") {
        let count = be32(data, 8).unwrap_or(0);
        if face_index >= count {
            return Vec::new();
        }
        be32(data, 12 + (face_index as usize) * 4).unwrap_or(0) as usize
    } else {
        0
    };

    let Some(num_tables) = be16(data, sfnt_offset + 4) else {
        return Vec::new();
    };
    let mut cmap_off = None;
    for i in 0..num_tables as usize {
        let rec = sfnt_offset + 12 + i * 16;
        if data.get(rec..rec + 4) == Some(b"cmap") {
            cmap_off = be32(data, rec + 8).map(|v| v as usize);
            break;
        }
    }
    let Some(cmap) = cmap_off else {
        return Vec::new();
    };
    let Some(sub_count) = be16(data, cmap + 2) else {
        return Vec::new();
    };

    let mut format12_off = None;
    let mut format4_off = None;
    for i in 0..sub_count as usize {
        let rec = cmap + 4 + i * 8;
        let Some(pid) = be16(data, rec) else { continue };
        let Some(eid) = be16(data, rec + 2) else { continue };
        let Some(rel) = be32(data, rec + 4) else { continue };
        let sub = cmap + rel as usize;
        let fmt = be16(data, sub).unwrap_or(0);
        if (pid == 3 && eid == 10) || (pid == 0 && fmt == 12) {
            if fmt == 12 {
                format12_off = Some(sub);
            }
        } else if ((pid == 3 && eid == 1) || pid == 0) && fmt == 4 && format4_off.is_none() {
            format4_off = Some(sub);
        }
    }

    let mut chars = Vec::new();
    let max_glyphs = 2048usize;

    if let Some(sub) = format12_off {
        let num_groups = be32(data, sub + 12).unwrap_or(0) as usize;
        for g in 0..num_groups {
            let entry = sub + 16 + g * 12;
            let Some(start) = be32(data, entry) else { break };
            let Some(end) = be32(data, entry + 4) else { break };
            for cp in start..=end {
                if let Some(ch) = char::from_u32(cp)
                    && !ch.is_control()
                {
                    chars.push(ch);
                    if chars.len() >= max_glyphs {
                        return chars;
                    }
                }
            }
        }
        return chars;
    }

    if let Some(sub) = format4_off {
        let seg_count_x2 = be16(data, sub + 6).unwrap_or(0) as usize;
        let seg_count = seg_count_x2 / 2;
        let end_base = sub + 14;
        let start_base = end_base + seg_count_x2 + 2;
        for s in 0..seg_count {
            let Some(end_c) = be16(data, end_base + s * 2) else { break };
            let Some(start_c) = be16(data, start_base + s * 2) else { break };
            if start_c == 0xFFFF && end_c == 0xFFFF {
                break;
            }
            for cp in start_c..=end_c {
                if let Some(ch) = char::from_u32(cp as u32)
                    && !ch.is_control()
                {
                    chars.push(ch);
                    if chars.len() >= max_glyphs {
                        return chars;
                    }
                }
            }
        }
    }

    chars
}
