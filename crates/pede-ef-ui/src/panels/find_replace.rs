use crate::icons::{draw_icon, small_icon_button, IconKind};
use crate::state::{
    AppState, FindMatch, FindMatchMode, FindPageScope, FindTargetKind,
};
use crate::theme::to_color32;
use eframe::egui;
use pede_ef_render::{ObjectStyleUpdate, ObjectTransform, VisualObjectKind, VisualPageObject};
use std::collections::{BTreeMap, BTreeSet};

pub fn show_find_replace_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        draw_icon(ui.painter(), rect, IconKind::Search, accent);
        ui.heading("Find & Replace");
    });

    if state.handle.is_none() || state.cached_pdf_bytes.is_none() {
        ui.separator();
        ui.label("Open a PDF to search and replace text, images, or vector objects.");
        return;
    }
    ui.separator();

    // Target selector
    ui.horizontal(|ui| {
        ui.label("Target:");
        for (kind, name) in [
            (FindTargetKind::Text, "Text"),
            (FindTargetKind::Image, "Images"),
            (FindTargetKind::Vector, "Vectors"),
            (FindTargetKind::All, "All"),
        ] {
            if ui
                .selectable_label(state.find_target_kind == kind, name)
                .clicked()
            {
                state.find_target_kind = kind;
                state.find_match_mode = match kind {
                    FindTargetKind::Text => FindMatchMode::Content,
                    FindTargetKind::Image => FindMatchMode::Content,
                    FindTargetKind::Vector => FindMatchMode::Color,
                    FindTargetKind::All => FindMatchMode::ObjectName,
                };
            }
        }
    });

    // Match criterion per target type
    match state.find_target_kind {
        FindTargetKind::Text => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Match by:");
                for (mode, lbl) in [
                    (FindMatchMode::Content, "Content"),
                    (FindMatchMode::FontName, "Font"),
                    (FindMatchMode::FontSize, "Size"),
                    (FindMatchMode::Color, "Color"),
                    (FindMatchMode::ObjectName, "Name / ID"),
                ] {
                    ui.selectable_value(&mut state.find_match_mode, mode, lbl);
                }
            });
            match state.find_match_mode {
                FindMatchMode::Content | FindMatchMode::ObjectName => {
                    let hint = if state.find_match_mode == FindMatchMode::Content {
                        "Text to find..."
                    } else {
                        "Object #index or text snippet (empty = all)..."
                    };
                    let enter = ui
                        .add(
                            egui::TextEdit::singleline(&mut state.find_query)
                                .desired_width(ui.available_width())
                                .hint_text(hint),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.checkbox(&mut state.find_case_sensitive, "Case sensitive");
                    if enter {
                        run_find_search(state);
                    }
                }
                FindMatchMode::FontName => {
                    ui.horizontal(|ui| {
                        let enter = ui
                            .add(
                                egui::TextEdit::singleline(&mut state.find_font_filter)
                                    .desired_width((ui.available_width() - 96.0).max(110.0))
                                    .hint_text("Font family substring (e.g. Helvetica, Times)..."),
                            )
                            .lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter {
                            run_find_search(state);
                        }
                        if ui.small_button("Use Sel").clicked() {
                            if let Some(vo) = state.selected_visual_object() {
                                if let Some(fn_name) = &vo.font_name {
                                    state.find_font_filter = fn_name.clone();
                                }
                            }
                        }
                    });
                }
                FindMatchMode::FontSize => {
                    ui.horizontal(|ui| {
                        ui.label("Min:");
                        ui.add(
                            egui::DragValue::new(&mut state.find_size_min)
                                .speed(0.2)
                                .range(1.0..=500.0)
                                .suffix(" pt"),
                        );
                        ui.label("Max:");
                        ui.add(
                            egui::DragValue::new(&mut state.find_size_max)
                                .speed(0.2)
                                .range(1.0..=500.0)
                                .suffix(" pt"),
                        );
                        if ui.small_button("Use Sel").clicked() {
                            if let Some(s) = state
                                .selected_visual_object()
                                .and_then(|o| o.font_size_pt)
                            {
                                state.find_size_min = (s - 0.5).max(1.0);
                                state.find_size_max = s + 0.5;
                            }
                        }
                    });
                }
                FindMatchMode::Color => {
                    ui.horizontal(|ui| {
                        ui.label("Text color:");
                        ui.color_edit_button_srgb(&mut state.find_color_filter);
                        if ui.small_button("Pick Selected").clicked() {
                            if let Some(rgba) = state
                                .selected_visual_object()
                                .and_then(|o| o.fill_rgba)
                            {
                                state.find_color_filter = [rgba[0], rgba[1], rgba[2]];
                            }
                        }
                    });
                }
            }
        }
        FindTargetKind::Image => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Match by:");
                ui.selectable_value(&mut state.find_match_mode, FindMatchMode::Content, "Same Image");
                ui.selectable_value(
                    &mut state.find_match_mode,
                    FindMatchMode::ObjectName,
                    "Name / Size / All",
                );
            });
            match state.find_match_mode {
                FindMatchMode::Content => {
                    ui.horizontal(|ui| {
                        if let Some(sig) = state.find_image_sig {
                            ui.monospace(format!("Sig: 0x{:08x}", sig as u32));
                        } else {
                            ui.weak("No reference image picked");
                        }
                        if ui.small_button("Pick Selected Image").clicked() {
                            if let Some(vo) = state.selected_visual_object() {
                                if vo.kind == VisualObjectKind::Image {
                                    state.find_image_sig = vo.image_signature;
                                }
                            }
                        }
                        if state.find_image_sig.is_some() && ui.small_button("Clear").clicked() {
                            state.find_image_sig = None;
                        }
                    });
                }
                _ => {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.find_query)
                            .desired_width(ui.available_width())
                            .hint_text("Optional #index or WxH filter (empty = all images)..."),
                    );
                }
            }
        }
        FindTargetKind::Vector | FindTargetKind::All => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Match by:");
                ui.selectable_value(&mut state.find_match_mode, FindMatchMode::Color, "Color");
                ui.selectable_value(
                    &mut state.find_match_mode,
                    FindMatchMode::ObjectName,
                    "Name / All",
                );
            });
            if state.find_match_mode == FindMatchMode::Color {
                ui.horizontal(|ui| {
                    ui.label("Fill / Stroke color:");
                    ui.color_edit_button_srgb(&mut state.find_color_filter);
                    if ui.small_button("Pick Selected").clicked() {
                        if let Some(vo) = state.selected_visual_object() {
                            if let Some(c) = vo.fill_rgba.or(vo.stroke_rgba) {
                                state.find_color_filter = [c[0], c[1], c[2]];
                            }
                        }
                    }
                });
            } else {
                ui.add(
                    egui::TextEdit::singleline(&mut state.find_query)
                        .desired_width(ui.available_width())
                        .hint_text("Optional #index, dimension, or text (empty = all)..."),
                );
            }
        }
    }

    // Page scope filter
    ui.horizontal_wrapped(|ui| {
        ui.label("Pages:");
        ui.selectable_value(&mut state.find_page_scope, FindPageScope::CurrentPage, "Current");
        ui.selectable_value(&mut state.find_page_scope, FindPageScope::AllPages, "All");
        ui.selectable_value(&mut state.find_page_scope, FindPageScope::CustomRange, "Range");
        if state.find_page_scope == FindPageScope::CustomRange {
            ui.add(
                egui::TextEdit::singleline(&mut state.find_custom_pages)
                    .desired_width(88.0)
                    .hint_text("1,3-5"),
            );
        }
    });

    ui.add_space(3.0);
    ui.horizontal(|ui| {
        if ui.button("Find All").clicked() {
            run_find_search(state);
        }
        let count = state.find_results.len();
        if count > 0 {
            if small_icon_button(ui, IconKind::ChevronLeft, "", false, accent, "Previous match").clicked()
            {
                let cur = state.find_active_idx.unwrap_or(0);
                let prev = if cur == 0 { count - 1 } else { cur - 1 };
                jump_to_match(state, prev);
            }
            if small_icon_button(ui, IconKind::ChevronRight, "", false, accent, "Next match").clicked() {
                let cur = state.find_active_idx.unwrap_or(0);
                let next = (cur + 1) % count;
                jump_to_match(state, next);
            }
            let pos_str = state
                .find_active_idx
                .map(|i| format!("{} / {}", i + 1, count))
                .unwrap_or_else(|| format!("{count} match(es)"));
            ui.strong(pos_str);
            if ui.small_button("Clear").clicked() {
                state.find_results.clear();
                state.find_active_idx = None;
            }
        } else {
            ui.weak("0 matches");
        }
    });

    // Replace section (always visible directly)
    ui.separator();
    ui.group(|ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                draw_icon(ui.painter(), r, IconKind::Replace, accent);
                ui.strong("Replace");
            });
            match state.find_target_kind {
                FindTargetKind::Text => {
                    ui.horizontal(|ui| {
                        ui.label("New text:");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.replace_text)
                                .desired_width(ui.available_width()),
                        );
                    });
                    ui.checkbox(&mut state.replace_apply_font, "Change Font:");
                    if state.replace_apply_font {
                        let sel_lbl = state.replace_font_name.clone();
                        if let Some(choice) = crate::widgets::show_grouped_font_picker(
                            ui,
                            "find_replace_font_combo",
                            state,
                            &sel_lbl,
                        ) {
                            state.replace_font_name = choice.family;
                            state.replace_font_bytes = choice.ttf_bytes;
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut state.replace_apply_color, "Color:");
                        if state.replace_apply_color {
                            ui.color_edit_button_srgb(&mut state.replace_color_rgb);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let has_active = state.find_active_idx.is_some();
                        if ui
                            .add_enabled(has_active, egui::Button::new("Replace Selected"))
                            .clicked()
                        {
                            apply_replace_text(state, false);
                        }
                        if ui
                            .add_enabled(!state.find_results.is_empty(), egui::Button::new("Replace All"))
                            .clicked()
                        {
                            apply_replace_text(state, true);
                        }
                        if ui
                            .add_enabled(!state.find_results.is_empty(), egui::Button::new("Delete Matches"))
                            .clicked()
                        {
                            delete_all_matches(state);
                        }
                    });
                }
                FindTargetKind::Image => {
                    ui.horizontal(|ui| {
                        if ui.button("Choose Replacement Image...").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Images", &["png", "jpg", "jpeg", "bmp", "webp"])
                                .pick_file()
                            {
                                if let Ok(bytes) = std::fs::read(&path) {
                                    state.replace_image_bytes = Some(bytes);
                                    state.replace_image_name = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| "image".into());
                                }
                            }
                        }
                        if !state.replace_image_name.is_empty() {
                            ui.weak(&state.replace_image_name);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let has_img = state.replace_image_bytes.is_some();
                        if ui
                            .add_enabled(
                                has_img && state.find_active_idx.is_some(),
                                egui::Button::new("Replace Selected"),
                            )
                            .clicked()
                        {
                            apply_replace_image(state, false);
                        }
                        if ui
                            .add_enabled(
                                has_img && !state.find_results.is_empty(),
                                egui::Button::new("Replace All"),
                            )
                            .clicked()
                        {
                            apply_replace_image(state, true);
                        }
                        if ui
                            .add_enabled(!state.find_results.is_empty(), egui::Button::new("Delete Matches"))
                            .clicked()
                        {
                            delete_all_matches(state);
                        }
                    });
                }
                FindTargetKind::Vector | FindTargetKind::All => {
                    ui.horizontal(|ui| {
                        ui.label("Replacement Fill Color:");
                        ui.color_edit_button_srgb(&mut state.replace_color_rgb);
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(state.find_active_idx.is_some(), egui::Button::new("Recolor Selected"))
                            .clicked()
                        {
                            apply_replace_vector_color(state, false);
                        }
                        if ui
                            .add_enabled(!state.find_results.is_empty(), egui::Button::new("Recolor All"))
                            .clicked()
                        {
                            apply_replace_vector_color(state, true);
                        }
                        if ui
                            .add_enabled(!state.find_results.is_empty(), egui::Button::new("Delete Matches"))
                            .clicked()
                        {
                            delete_all_matches(state);
                        }
                    });
                }
            }
        });

    // Scrollable results list
    ui.separator();
    let results_snapshot = state.find_results.clone();
    let active_idx = state.find_active_idx;
    let mut jump_target: Option<usize> = None;

    egui::ScrollArea::vertical()
        .id_salt("find_results_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (idx, m) in results_snapshot.iter().enumerate() {
                let selected = active_idx == Some(idx);
                let fill = if selected {
                    accent.gamma_multiply(0.24)
                } else {
                    to_color32(&state.theme.active.colors.panel_bg)
                };
                let frame = egui::Frame::NONE
                    .fill(fill)
                    .stroke(egui::Stroke::new(
                        if selected { 1.5 } else { 1.0 },
                        if selected {
                            accent
                        } else {
                            to_color32(&state.theme.active.colors.border)
                        },
                    ))
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::same(5));
                let resp = frame
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.strong(format!("P{} #{}", m.page_index + 1, m.object_index));
                            ui.label(&m.label);
                        });
                        if !m.detail.is_empty() {
                            ui.label(egui::RichText::new(&m.detail).small().weak());
                        }
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp.clicked() {
                    jump_target = Some(idx);
                }
            }
        });

    if let Some(idx) = jump_target {
        jump_to_match(state, idx);
    }
}

fn target_pages(state: &AppState) -> Vec<usize> {
    let total = state.page_count();
    if total == 0 {
        return Vec::new();
    }
    match state.find_page_scope {
        FindPageScope::CurrentPage => vec![state.active_page.min(total - 1)],
        FindPageScope::AllPages => (0..total).collect(),
        FindPageScope::CustomRange => {
            let mut set = BTreeSet::new();
            for part in state.find_custom_pages.split(',') {
                let p = part.trim();
                if let Some((a, b)) = p.split_once('-') {
                    if let (Ok(s), Ok(e)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                        for v in s.max(1)..=e.min(total) {
                            set.insert(v - 1);
                        }
                    }
                } else if let Ok(v) = p.parse::<usize>() {
                    if v >= 1 && v <= total {
                        set.insert(v - 1);
                    }
                }
            }
            if set.is_empty() {
                vec![state.active_page.min(total - 1)]
            } else {
                set.into_iter().collect()
            }
        }
    }
}

fn color_close(rgba: [u8; 4], rgb: [u8; 3]) -> bool {
    (rgba[0] as i16 - rgb[0] as i16).abs() <= 14
        && (rgba[1] as i16 - rgb[1] as i16).abs() <= 14
        && (rgba[2] as i16 - rgb[2] as i16).abs() <= 14
}

fn matches_object(
    state: &AppState,
    o: &VisualPageObject,
    page_w_pt: f64,
    page_h_pt: f64,
) -> bool {
    if !o.visible || is_bg_rect(o, page_w_pt, page_h_pt) {
        return false;
    }
    let kind_ok = match state.find_target_kind {
        FindTargetKind::All => true,
        FindTargetKind::Text => o.kind == VisualObjectKind::Text,
        FindTargetKind::Image => o.kind == VisualObjectKind::Image,
        FindTargetKind::Vector => o.kind == VisualObjectKind::Path,
    };
    if !kind_ok {
        return false;
    }
    let q = state.find_query.trim();
    match state.find_target_kind {
        FindTargetKind::Text => match state.find_match_mode {
            FindMatchMode::Content => {
                let txt = o.text.as_deref().unwrap_or("");
                if q.is_empty() {
                    true
                } else if state.find_case_sensitive {
                    txt.contains(q)
                } else {
                    txt.to_ascii_lowercase().contains(&q.to_ascii_lowercase())
                }
            }
            FindMatchMode::FontName => {
                let fq = state.find_font_filter.trim().to_ascii_lowercase();
                if fq.is_empty() {
                    true
                } else {
                    o.font_name
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&fq)
                }
            }
            FindMatchMode::FontSize => {
                let sz = o.font_size_pt.unwrap_or(12.0);
                sz >= state.find_size_min.min(state.find_size_max) - 0.1
                    && sz <= state.find_size_max.max(state.find_size_min) + 0.1
            }
            FindMatchMode::Color => o
                .fill_rgba
                .is_some_and(|c| color_close(c, state.find_color_filter)),
            FindMatchMode::ObjectName => {
                if q.is_empty() {
                    true
                } else {
                    let needle = q.trim_start_matches('#').to_ascii_lowercase();
                    format!("{}", o.object_index).contains(&needle)
                        || o.text
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .contains(&needle)
                }
            }
        },
        FindTargetKind::Image => match state.find_match_mode {
            FindMatchMode::Content => match state.find_image_sig {
                Some(sig) => o.image_signature == Some(sig),
                None => true,
            },
            _ => {
                if q.is_empty() {
                    true
                } else {
                    let needle = q.trim_start_matches('#').to_ascii_lowercase();
                    let size_str = format!("{:.0}x{:.0}", o.width_pt, o.height_pt);
                    format!("{}", o.object_index).contains(&needle)
                        || size_str.contains(&needle)
                }
            }
        },
        FindTargetKind::Vector | FindTargetKind::All => match state.find_match_mode {
            FindMatchMode::Color => {
                o.fill_rgba
                    .is_some_and(|c| color_close(c, state.find_color_filter))
                    || o.stroke_rgba
                        .is_some_and(|c| color_close(c, state.find_color_filter))
            }
            _ => {
                if q.is_empty() {
                    true
                } else {
                    let needle = q.trim_start_matches('#').to_ascii_lowercase();
                    format!("{}", o.object_index).contains(&needle)
                        || format!("{:.0}x{:.0}", o.width_pt, o.height_pt).contains(&needle)
                        || o.text
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .contains(&needle)
                }
            }
        },
    }
}

fn is_bg_rect(o: &VisualPageObject, pw: f64, ph: f64) -> bool {
    if o.kind != VisualObjectKind::Path || o.object_index != 0 || pw <= 1.0 || ph <= 1.0 {
        return false;
    }
    o.width_pt >= pw * 0.95 && o.height_pt >= ph * 0.95
}

pub fn run_find_search(state: &mut AppState) {
    let Some(bytes) = state.cached_pdf_bytes.as_ref().cloned() else {
        return;
    };
    let pages = target_pages(state);
    let mut matches = Vec::new();
    for p in pages {
        let layout = if p == state.active_page && !state.visual_layout.objects.is_empty() {
            state.visual_layout.clone()
        } else {
            state
                .renderer
                .inspect_page_visual_objects(&bytes, p)
                .unwrap_or_default()
        };
        for o in &layout.objects {
            if matches_object(state, o, layout.width_pt, layout.height_pt) {
                let (label, detail) = match o.kind {
                    VisualObjectKind::Text => (
                        o.text
                            .as_deref()
                            .unwrap_or("")
                            .chars()
                            .take(44)
                            .collect::<String>(),
                        format!(
                            "{} {:.1}pt",
                            o.font_name.as_deref().unwrap_or("Font"),
                            o.font_size_pt.unwrap_or(12.0)
                        ),
                    ),
                    VisualObjectKind::Image => (
                        format!("Image ({:.0}x{:.0} pt)", o.width_pt, o.height_pt),
                        o.image_signature
                            .map(|s| format!("sig 0x{:08x}", s as u32))
                            .unwrap_or_default(),
                    ),
                    VisualObjectKind::Path => (
                        format!("Vector ({:.0}x{:.0} pt)", o.width_pt, o.height_pt),
                        format!("fill={:?} stroke={:?}", o.is_filled, o.is_stroked),
                    ),
                    _ => (
                        format!("{:?}", o.kind),
                        format!("{:.0}x{:.0} pt", o.width_pt, o.height_pt),
                    ),
                };
                matches.push(FindMatch {
                    page_index: p,
                    object_index: o.object_index,
                    kind: o.kind,
                    label,
                    detail,
                    bounds_pt: [o.x_pt, o.y_pt, o.x_pt + o.width_pt, o.y_pt + o.height_pt],
                });
            }
        }
    }
    let total = matches.len();
    state.find_results = matches;
    state.find_active_idx = if total > 0 { Some(0) } else { None };
    if total > 0 {
        jump_to_match(state, 0);
    }
    state.log(format!("Find matched {total} item(s)"));
}

fn jump_to_match(state: &mut AppState, idx: usize) {
    let Some(m) = state.find_results.get(idx).cloned() else {
        return;
    };
    state.find_active_idx = Some(idx);
    if state.active_page != m.page_index {
        state.set_active_page(m.page_index);
    }
    state.selected_visual_objects.clear();
    state.selected_visual_objects.insert(m.object_index);
    state.selected_visual_object_index = Some(m.object_index);
    state.inline_edit_active = false;
}

fn target_matches_by_page(state: &AppState, all: bool) -> BTreeMap<usize, Vec<usize>> {
    let mut map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    if all {
        for m in &state.find_results {
            map.entry(m.page_index).or_default().push(m.object_index);
        }
    } else if let Some(m) = state.find_active_idx.and_then(|i| state.find_results.get(i)) {
        map.entry(m.page_index).or_default().push(m.object_index);
    }
    map
}

fn apply_replace_text(state: &mut AppState, all: bool) {
    let Some(mut bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let by_page = target_matches_by_page(state, all);
    if by_page.is_empty() {
        return;
    }

    let font_bytes = if state.replace_apply_font && !state.replace_font_name.trim().is_empty() {
        state.replace_font_bytes.clone().or_else(|| {
            state
                .theme
                .load_family_bytes(state.replace_font_name.trim(), false, false)
        })
    } else {
        None
    };

    let mut replaced_count = 0usize;
    for (page_idx, indices) in by_page {
        let layout = state
            .renderer
            .inspect_page_visual_objects(&bytes, page_idx)
            .unwrap_or_default();
        for &obj_idx in &indices {
            if let Some(vo) = layout.objects.iter().find(|o| o.object_index == obj_idx) {
                let orig = vo.text.as_deref().unwrap_or("");
                let new_str = if state.find_match_mode == FindMatchMode::Content
                    && !state.find_query.is_empty()
                {
                    replace_substring(
                        orig,
                        &state.find_query,
                        &state.replace_text,
                        state.find_case_sensitive,
                    )
                } else if !state.replace_text.is_empty() {
                    state.replace_text.clone()
                } else {
                    orig.to_string()
                };
                if new_str != orig {
                    if let Ok((nb, _)) = state.renderer.edit_text_object_in_original_font(
                        &bytes, page_idx, obj_idx, &new_str,
                    ) {
                        bytes = nb;
                        replaced_count += 1;
                    }
                }
            }
        }
        if state.replace_apply_font && !state.replace_font_name.trim().is_empty() {
            if let Ok(nb) = state.renderer.change_text_objects_font(
                &bytes,
                page_idx,
                &indices,
                state.replace_font_name.trim(),
                font_bytes.as_deref(),
            ) {
                bytes = nb;
            }
        }
        if state.replace_apply_color {
            let [r, g, b] = state.replace_color_rgb;
            let style = ObjectStyleUpdate {
                fill_rgba: Some([r, g, b, 255]),
                fill_enabled: Some(true),
                ..Default::default()
            };
            if let Ok(nb) = state
                .renderer
                .set_objects_style(&bytes, page_idx, &indices, &style)
            {
                bytes = nb;
            }
        }
    }

    state.apply_pdfium_mutation(
        format!("Replaced text on {} object(s)", replaced_count),
        bytes,
    );
    run_find_search(state);
}

fn replace_substring(src: &str, query: &str, rep: &str, case_sensitive: bool) -> String {
    if case_sensitive || query.is_empty() {
        return src.replace(query, rep);
    }
    let lower_src = src.to_ascii_lowercase();
    let lower_q = query.to_ascii_lowercase();
    if lower_src.len() != src.len() {
        return src.replace(query, rep);
    }
    let mut out = String::with_capacity(src.len());
    let mut pos = 0;
    while let Some(idx) = lower_src[pos..].find(&lower_q) {
        out.push_str(&src[pos..pos + idx]);
        out.push_str(rep);
        pos += idx + query.len();
    }
    out.push_str(&src[pos..]);
    out
}

fn apply_replace_image(state: &mut AppState, all: bool) {
    let Some(img_bytes) = state.replace_image_bytes.as_ref().cloned() else {
        return;
    };
    let Some(mut bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let by_page = target_matches_by_page(state, all);
    let mut replaced = 0usize;
    for (page_idx, indices) in by_page {
        for obj_idx in indices {
            if let Ok(nb) = state
                .renderer
                .replace_image_object(&bytes, page_idx, obj_idx, &img_bytes)
            {
                bytes = nb;
                replaced += 1;
            }
        }
    }
    if replaced > 0 {
        state.apply_pdfium_mutation(format!("Replaced {} image(s)", replaced), bytes);
        run_find_search(state);
    }
}

fn apply_replace_vector_color(state: &mut AppState, all: bool) {
    let Some(mut bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let by_page = target_matches_by_page(state, all);
    let [r, g, b] = state.replace_color_rgb;
    let style = ObjectStyleUpdate {
        fill_rgba: Some([r, g, b, 255]),
        fill_enabled: Some(true),
        ..Default::default()
    };
    let mut count = 0usize;
    for (page_idx, indices) in by_page {
        if let Ok(nb) = state
            .renderer
            .set_objects_style(&bytes, page_idx, &indices, &style)
        {
            bytes = nb;
            count += indices.len();
        }
    }
    if count > 0 {
        state.apply_pdfium_mutation(format!("Recolored {} object(s)", count), bytes);
        run_find_search(state);
    }
}

fn delete_all_matches(state: &mut AppState) {
    let Some(mut bytes) = state.cached_pdf_bytes.as_ref().map(|b| b.as_ref().clone()) else {
        return;
    };
    let by_page = target_matches_by_page(state, true);
    let mut count = 0usize;
    for (page_idx, mut indices) in by_page {
        indices.sort_unstable();
        indices.dedup();
        if let Ok(nb) = state.renderer.transform_page_objects(
            &bytes,
            page_idx,
            &indices,
            ObjectTransform::Delete,
        ) {
            bytes = nb;
            count += indices.len();
        }
    }
    if count > 0 {
        state.apply_pdfium_mutation(format!("Deleted {} matched object(s)", count), bytes);
        state.find_results.clear();
        state.find_active_idx = None;
    }
}
