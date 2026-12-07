use eframe::egui;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use pede_ef_plugin_api::{parse_hex_color, LoadedMod, ThemeMode, ThemeSpec};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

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

pub struct ThemeManager {
    pub active: ThemeSpec,
    pub active_path: Option<PathBuf>,
    pub available_themes: BTreeMap<String, PathBuf>,
    pub system_font_families: Vec<String>,
    font_db: fontdb::Database,
    _watcher: Option<RecommendedWatcher>,
    watch_rx: Option<Receiver<PathBuf>>,
    last_applied_font_key: String,
    last_applied_style_hash: u64,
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
            font_db,
            _watcher: watcher,
            watch_rx: Some(rx),
            last_applied_font_key: String::new(),
            last_applied_style_hash: 0,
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

        let bg_panel = to_color32(&t.colors.panel_bg);
        let bg_surface = to_color32(&t.colors.surface_bg);
        let bg_alt = to_color32(&t.colors.surface_alt);
        let border = to_color32(&t.colors.border);
        let border_strong = to_color32(&t.colors.border_strong);
        let text_primary = to_color32(&t.colors.text_primary);
        let accent = to_color32(&t.colors.accent);
        let accent_hover = to_color32(&t.colors.accent_hover);
        let sel_fill = to_color32(&t.colors.selection_fill);
        let sel_stroke = to_color32(&t.colors.selection_stroke);
        let rounding = t.metrics.rounding.clamp(0.0, 12.0) as u8;
        let bw = t.metrics.border_width.clamp(0.5, 3.0);

        visuals.panel_fill = bg_panel;
        visuals.window_fill = bg_panel;
        visuals.extreme_bg_color = to_color32(&t.colors.canvas_bg);
        visuals.faint_bg_color = bg_alt;
        visuals.override_text_color = Some(text_primary);
        visuals.window_corner_radius = egui::CornerRadius::same(rounding);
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
        visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(rounding);

        visuals.widgets.hovered.bg_fill = bg_alt;
        visuals.widgets.hovered.weak_bg_fill = bg_alt;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(bw, accent_hover);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, text_primary);
        visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(rounding);

        visuals.widgets.active.bg_fill = accent;
        visuals.widgets.active.weak_bg_fill = accent;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(bw, accent_hover);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        visuals.widgets.active.corner_radius = egui::CornerRadius::same(rounding);

        visuals.widgets.open.bg_fill = bg_alt;
        visuals.widgets.open.bg_stroke = egui::Stroke::new(bw, border_strong);
        visuals.widgets.open.corner_radius = egui::CornerRadius::same(rounding);

        ctx.set_visuals(visuals);

        let mut style = (*ctx.global_style()).clone();
        style.spacing.item_spacing = egui::vec2(t.metrics.spacing, t.metrics.spacing * 0.75);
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
        t.colors.canvas_bg.hash(&mut h);
        t.colors.border.hash(&mut h);
        t.colors.border_strong.hash(&mut h);
        t.colors.text_primary.hash(&mut h);
        t.colors.accent.hash(&mut h);
        t.colors.accent_hover.hash(&mut h);
        t.colors.selection_fill.hash(&mut h);
        t.colors.selection_stroke.hash(&mut h);
        t.metrics.rounding.to_bits().hash(&mut h);
        t.metrics.border_width.to_bits().hash(&mut h);
        t.metrics.spacing.to_bits().hash(&mut h);
        t.metrics.panel_padding.to_bits().hash(&mut h);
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
            .or_else(|| self.load_family_bytes(&self.active.typography.ui_font_family));

        if let Some(bytes) = ui_bytes {
            defs.font_data.insert(
                "custom_ui".into(),
                egui::FontData::from_owned(bytes).into(),
            );
            if let Some(list) = defs.families.get_mut(&egui::FontFamily::Proportional) {
                list.insert(0, "custom_ui".into());
            }
        }

        if let Some(mono_bytes) = self.load_family_bytes(&self.active.typography.mono_font_family) {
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

    fn load_family_bytes(&self, family: &str) -> Option<Vec<u8>> {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            ..Default::default()
        };
        let face_id = self.font_db.query(&query)?;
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
