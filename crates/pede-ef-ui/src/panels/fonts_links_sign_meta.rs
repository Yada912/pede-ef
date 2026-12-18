use crate::canvas::copy_text_to_clipboard;
use crate::icons::{danger_icon_button, small_icon_button, IconKind};
use crate::state::{format_byte_size, ActiveTool, AppState, ViewedFontRef};
use crate::theme::{extract_sfnt_codepoints, to_color32};
use crate::widgets::panel_section_card;
use eframe::egui;
use pede_ef_core::ops::export::save_document_to_bytes;
use pede_ef_core::ops::fonts::{
    extract_font_binary, extract_glyph_svg, generate_font_set_package, inspect_sfnt_metrics,
};
use pede_ef_core::ops::fs_props::{
    parse_local_datetime_to_unix, write_os_file_attributes, write_os_file_timestamps,
};
use pede_ef_core::ops::links::{remove_link, update_link, LinkTarget};
use pede_ef_core::ops::metadata::{
    extract_pdf_revision_bytes, format_pdf_date_human, human_to_pdf_date, local_now_human,
    pdf_date_now, write_catalog_attributes, write_metadata,
};
use pede_ef_core::ops::sign::{
    add_signature, remove_digital_signature, update_signature_metadata,
    write_catalog_signature_perms, SignatureAppearance, SignatureOptions,
};
use pede_ef_core::ops::svg::{add_svg_to_page, SvgPlacement};
use pede_ef_core::{atomic_write, PdfDocumentHandle};

pub fn show_fonts_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let accent = to_color32(&state.theme.active.colors.accent);

    if state.handle.is_some() {
        state.ensure_panel_inspection_synced(true);
    }

    ui.horizontal_wrapped(|ui| {
        if state.handle.is_some() && ui.button("Generate Font Set & Searcher Handoff...").clicked() {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                if let Some(doc) = state.handle.as_ref().and_then(|h| h.doc()) {
                    match generate_font_set_package(doc, &dir, None) {
                        Ok(rep) => {
                            state.log(format!(
                                "Generated font searcher handoff ({} fonts) at {}",
                                rep.artifacts.len(),
                                rep.handoff_html
                            ));
                        }
                        Err(e) => state.log(format!("Font export failed: {e}")),
                    }
                }
            }
        }
        ui.add(
            egui::TextEdit::singleline(&mut state.font_viewer_search)
                .desired_width((ui.available_width() - 8.0).clamp(110.0, 240.0))
                .hint_text("Search document / scanned / system fonts..."),
        );
    });
    ui.separator();

    let q = state.font_viewer_search.trim().to_ascii_lowercase();
    let doc_fonts = state.doc_fonts.clone();
    let gen_fonts = state.generated_vector_fonts.clone();
    let atlases = state.glyph_atlases.clone();
    let sys_families: Vec<(String, usize)> = state
        .theme
        .system_font_styles
        .iter()
        .filter(|(fam, _)| q.is_empty() || fam.to_ascii_lowercase().contains(&q))
        .take(60)
        .map(|(f, st)| (f.clone(), st.len()))
        .collect();

    // Auto-select first available font if none chosen yet
    if state.font_viewer_selected.is_none() {
        if !doc_fonts.is_empty() {
            state.font_viewer_selected = Some(ViewedFontRef::Document(0));
        } else if let Some(gf) = gen_fonts.first() {
            state.font_viewer_selected = Some(ViewedFontRef::GeneratedVector(gf.id));
        } else if let Some(at) = atlases.first() {
            state.font_viewer_selected = Some(ViewedFontRef::ScannedAtlas(at.id));
        } else if let Some((fam, _)) = sys_families.first() {
            state.font_viewer_selected = Some(ViewedFontRef::System {
                family: fam.clone(),
                style_idx: 0,
            });
        }
    }

    // 1. Categorized Font List
    egui::CollapsingHeader::new(format!("Document Fonts ({})", doc_fonts.len()))
        .default_open(true)
        .show(ui, |ui| {
            if doc_fonts.is_empty() {
                ui.weak("Open a PDF to list document fonts.");
            }
            for (idx, f) in doc_fonts.iter().enumerate() {
                if !q.is_empty() && !f.clean_name.to_ascii_lowercase().contains(&q) {
                    continue;
                }
                let sel = state.font_viewer_selected == Some(ViewedFontRef::Document(idx));
                let tag = if f.embedded_stream_id.is_some() { "Embedded" } else { "Unembedded" };
                if ui
                    .selectable_label(sel, format!("{} [{} · {} pages]", f.clean_name, tag, f.used_pages.len()))
                    .clicked()
                {
                    state.font_viewer_selected = Some(ViewedFontRef::Document(idx));
                }
            }
        });

    let scanned_total = gen_fonts.len() + atlases.len();
    egui::CollapsingHeader::new(format!("Scanned & Generated Fonts ({scanned_total})"))
        .default_open(true)
        .show(ui, |ui| {
            if scanned_total == 0 {
                ui.weak("Run OCR (Vector .ttf or Crop Atlas mode) to create scanned fonts.");
            }
            for gf in &gen_fonts {
                if !q.is_empty() && !gf.name.to_ascii_lowercase().contains(&q) {
                    continue;
                }
                let sel = state.font_viewer_selected == Some(ViewedFontRef::GeneratedVector(gf.id));
                let badge = if gf.from_vectors { "Vector Paths .ttf" } else { "Scan Trace .ttf" };
                if ui
                    .selectable_label(sel, format!("{} [{} · {} glyphs]", gf.name, badge, gf.chars.len()))
                    .clicked()
                {
                    state.font_viewer_selected = Some(ViewedFontRef::GeneratedVector(gf.id));
                }
            }
            for at in &atlases {
                if !q.is_empty() && !at.name.to_ascii_lowercase().contains(&q) {
                    continue;
                }
                let sel = state.font_viewer_selected == Some(ViewedFontRef::ScannedAtlas(at.id));
                if ui
                    .selectable_label(sel, format!("{} [Cropped Atlas · {} glyphs]", at.name, at.glyphs.len()))
                    .clicked()
                {
                    state.font_viewer_selected = Some(ViewedFontRef::ScannedAtlas(at.id));
                }
            }
        });

    egui::CollapsingHeader::new(format!("Machine / System Fonts ({})", state.theme.system_font_styles.len()))
        .default_open(doc_fonts.is_empty() && scanned_total == 0)
        .show(ui, |ui| {
            for (fam, style_count) in &sys_families {
                let is_fam_sel = matches!(
                    &state.font_viewer_selected,
                    Some(ViewedFontRef::System { family, .. }) if family == fam
                );
                let label = if *style_count > 1 {
                    format!("{fam} ({style_count} styles)")
                } else {
                    fam.clone()
                };
                if ui.selectable_label(is_fam_sel, label).clicked() {
                    state.font_viewer_selected = Some(ViewedFontRef::System {
                        family: fam.clone(),
                        style_idx: 0,
                    });
                }
            }
        });

    ui.separator();

    // 2. Selected Font Inspector, Document Usages, Specimen Preview & Glyph Grid
    let Some(sel_ref) = state.font_viewer_selected.clone() else {
        ui.weak("Select any font above to inspect its properties, document usage, and glyphs.");
        return;
    };

    let mut copy_char: Option<char> = None;
    let mut jump_page: Option<usize> = None;
    let mut active_font_bytes: Option<Vec<u8>> = None;

    match sel_ref {
        ViewedFontRef::Document(idx) => {
            if let Some(f) = doc_fonts.get(idx) {
                active_font_bytes = state.handle.as_ref().and_then(|h| h.doc()).and_then(|doc| {
                    extract_font_binary(doc, f).ok().map(|(bytes, _)| bytes)
                });
                let base_fam = f
                    .clean_name
                    .split(['-', ','])
                    .next()
                    .unwrap_or(&f.clean_name)
                    .to_ascii_lowercase();
                let sibling_doc_variants: Vec<(usize, String)> = doc_fonts
                    .iter()
                    .enumerate()
                    .filter(|(_, df)| {
                        df.clean_name
                            .split(['-', ','])
                            .next()
                            .unwrap_or(&df.clean_name)
                            .to_ascii_lowercase()
                            == base_fam
                    })
                    .map(|(di, df)| (di, df.clean_name.clone()))
                    .collect();

                panel_section_card(ui, &f.clean_name, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if f.is_bold {
                            ui.small("[Bold]");
                        }
                        if f.is_italic {
                            ui.small("[Italic]");
                        }
                        if f.is_monospace {
                            ui.small("[Mono]");
                        }
                        if f.is_serif {
                            ui.small("[Serif]");
                        }
                        if !f.complete_languages.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(16, 185, 129),
                                format!("Full: {}", f.complete_languages.join(", ")),
                            );
                        }
                    });
                    ui.small(format!(
                        "Base: {} | Subtype: {} | {} | {} glyphs ({:.0}% Latin)",
                        f.base_font,
                        f.subtype,
                        if f.is_subset { "Subset" } else { "Full" },
                        f.glyph_count,
                        f.latin_coverage_pct,
                    ));
                    if sibling_doc_variants.len() > 1 {
                        ui.horizontal_wrapped(|ui| {
                            ui.small("Document Styles:");
                            for (di, dname) in &sibling_doc_variants {
                                if ui.selectable_label(*di == idx, dname).clicked() {
                                    state.font_viewer_selected = Some(ViewedFontRef::Document(*di));
                                }
                            }
                        });
                    }
                    if let Some(ext) = f.extractable_format.as_deref()
                        && let Some(bytes) = active_font_bytes.as_ref()
                    {
                        if ui.small_button(format!("Extract Embedded Font (.{ext})...")).clicked() {
                            let default_name = format!(
                                "{}.{}",
                                f.clean_name
                                    .chars()
                                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                                    .collect::<String>(),
                                ext
                            );
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Font", &[ext, "ttf", "otf"])
                                .set_file_name(&default_name)
                                .save_file()
                            {
                                let _ = atomic_write(&path, bytes);
                                state.log(format!("Extracted '{}' to {}", f.clean_name, path.display()));
                            }
                        }
                    }

                    if !f.used_pages.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.small("Used on pages:");
                            for &pg in &f.used_pages {
                                if ui.small_button(format!("Page {}", pg + 1)).clicked() {
                                    jump_page = Some(pg);
                                }
                            }
                        });
                    }

                    let cache_key = format!(
                        "doc:{}:{}",
                        idx,
                        f.embedded_stream_id.map(|id| id.0).unwrap_or(0)
                    );
                    if state.font_viewer_cached_key != cache_key {
                        let mut chars = f.available_chars.clone();
                        if chars.is_empty()
                            && let Some(bytes) = active_font_bytes.as_ref()
                        {
                            chars = extract_sfnt_codepoints(bytes, 0);
                        }
                        state.font_viewer_cached_glyphs = chars;
                        state.font_viewer_cached_key = cache_key;
                    }

                    show_font_specimen_waterfall(ui, state, f.sample_text.as_str(), active_font_bytes.as_deref());
                    if let Some(ch) = show_glyph_char_grid(
                        ui,
                        state,
                        &state.font_viewer_cached_glyphs.clone(),
                        active_font_bytes.as_deref(),
                        accent,
                    ) {
                        copy_char = Some(ch);
                    }
                });
            }
        }
        ViewedFontRef::GeneratedVector(id) => {
            if let Some(gf) = gen_fonts.iter().find(|g| g.id == id).cloned() {
                active_font_bytes = Some(gf.ttf_bytes.clone());
                panel_section_card(ui, &gf.name, |ui| {
                    ui.small(if gf.from_vectors {
                        format!(
                            "Synthesized from PDF Vector Paths | {} glyphs | {} bytes",
                            gf.chars.len(),
                            gf.ttf_bytes.len()
                        )
                    } else {
                        format!(
                            "Synthesized from OCR Scan Contours | {} glyphs | {} bytes",
                            gf.chars.len(),
                            gf.ttf_bytes.len()
                        )
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button(format!("Source: Page {}", gf.source_page + 1)).clicked() {
                            jump_page = Some(gf.source_page);
                        }
                        if ui.small_button("Save .ttf...").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name(&format!("{}.ttf", gf.name))
                                .add_filter("TrueType Font", &["ttf"])
                                .save_file()
                            {
                                let _ = atomic_write(&path, &gf.ttf_bytes);
                                state.log(format!("Saved '{}' to {}", gf.name, path.display()));
                            }
                        }
                    });
                    show_font_specimen_waterfall(ui, state, "", Some(&gf.ttf_bytes));
                    if let Some(ch) = show_glyph_char_grid(ui, state, &gf.chars, Some(&gf.ttf_bytes), accent) {
                        copy_char = Some(ch);
                    }
                });
            }
        }
        ViewedFontRef::ScannedAtlas(id) => {
            if let Some(atlas) = atlases.iter().find(|a| a.id == id) {
                panel_section_card(ui, &atlas.name, |ui| {
                    ui.small(format!(
                        "Cropped Background-Removed Glyph Atlas | {} sprites | {} DPI",
                        atlas.glyphs.len(),
                        atlas.dpi
                    ));
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button(format!("Source: Page {}", atlas.source_page + 1)).clicked() {
                            jump_page = Some(atlas.source_page);
                        }
                        let matching_fields =
                            state.atlas_fields.iter().filter(|f| f.atlas_id == atlas.id).count();
                        ui.small(format!("{matching_fields} editable field(s) mapped"));
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.small("Specimen:");
                        ui.text_edit_singleline(&mut state.font_viewer_specimen);
                    });
                    for g in atlas.glyphs.values() {
                        state
                            .font_viewer_atlas_textures
                            .entry((atlas.id, g.ch))
                            .or_insert_with(|| {
                                let img = egui::ColorImage::from_rgba_unmultiplied(
                                    [g.width as usize, g.height as usize],
                                    &g.rgba,
                                );
                                ui.ctx().load_texture(
                                    format!("atlas_{}_{:x}", atlas.id, g.ch as u32),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                )
                            });
                    }
                    let preview_h = state.font_viewer_size.clamp(14.0, 42.0);
                    ui.horizontal_wrapped(|ui| {
                        for ch in state.font_viewer_specimen.chars().take(48) {
                            if ch.is_whitespace() {
                                ui.add_space(preview_h * 0.35);
                            } else if let Some(tex) = state.font_viewer_atlas_textures.get(&(atlas.id, ch)) {
                                let sz = tex.resolution_vec2();
                                let w = (sz.x / sz.y.max(1.0)) * preview_h;
                                ui.image((tex.id(), egui::vec2(w.max(4.0), preview_h)));
                            } else {
                                ui.small(ch.to_string());
                            }
                        }
                    });
                    ui.separator();
                    ui.strong(format!("Cropped Glyph Sprites ({})", atlas.glyphs.len()));
                    ui.horizontal_wrapped(|ui| {
                        for g in atlas.glyphs.values() {
                            if let Some(tex) = state.font_viewer_atlas_textures.get(&(atlas.id, g.ch)) {
                                let sz = tex.resolution_vec2();
                                let scale = (26.0 / sz.y.max(1.0)).min(26.0 / sz.x.max(1.0));
                                let resp = ui.vertical(|ui| {
                                    let ir = ui.add(
                                        egui::Image::new((tex.id(), sz * scale))
                                            .sense(egui::Sense::click()),
                                    );
                                    ui.small(format!("{}", g.ch));
                                    ir
                                });
                                if resp.inner.clicked() {
                                    copy_char = Some(g.ch);
                                }
                            }
                        }
                    });
                });
            }
        }
        ViewedFontRef::System { family, style_idx } => {
            if let Some(styles) = state.theme.system_font_styles.get(&family).cloned() {
                let idx = style_idx.min(styles.len().saturating_sub(1));
                let cur = &styles[idx];
                active_font_bytes = state.theme.load_face_bytes(cur.face_id);
                panel_section_card(ui, &format!("{family} — {}", cur.style_label), |ui| {
                    ui.small(format!(
                        "Weight: {} | {}{}",
                        cur.weight,
                        if cur.italic { "Italic" } else { "Upright" },
                        if cur.monospace { " | Monospace" } else { "" }
                    ));
                    ui.horizontal_wrapped(|ui| {
                        ui.small("Styles & Variants:");
                        for (si, st) in styles.iter().enumerate() {
                            if ui.selectable_label(si == idx, &st.style_label).clicked() {
                                state.font_viewer_selected = Some(ViewedFontRef::System {
                                    family: family.clone(),
                                    style_idx: si,
                                });
                            }
                        }
                    });
                    if ui.small_button("Export System Font File...").clicked()
                        && let Some(bytes) = active_font_bytes.as_ref()
                    {
                        let fname = format!(
                            "{}-{}.ttf",
                            family.replace(' ', ""),
                            cur.style_label.replace(' ', "")
                        );
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name(&fname)
                            .add_filter("Font", &["ttf", "otf"])
                            .save_file()
                        {
                            let _ = atomic_write(&path, bytes);
                            state.log(format!("Exported {fname} to {}", path.display()));
                        }
                    }

                    let cache_key = format!("sys:{family}:{}:{idx}", cur.weight);
                    if state.font_viewer_cached_key != cache_key {
                        state.font_viewer_cached_glyphs = state.theme.face_codepoints(cur.face_id);
                        state.font_viewer_cached_key = cache_key;
                    }
                    show_font_specimen_waterfall(ui, state, "", active_font_bytes.as_deref());
                    let chars_snap = state.font_viewer_cached_glyphs.clone();
                    if let Some(ch) = show_glyph_char_grid(
                        ui,
                        state,
                        &chars_snap,
                        active_font_bytes.as_deref(),
                        accent,
                    ) {
                        copy_char = Some(ch);
                    }
                });
            }
        }
    }

    let _ = active_font_bytes;

    if let Some(pg) = jump_page {
        state.set_active_page(pg);
    }
    if let Some(ch) = copy_char {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        copy_text_to_clipboard(state, s, &format!("glyph '{}' (U+{:04X})", ch, ch as u32));
    }
}

fn show_font_specimen_waterfall(
    ui: &mut egui::Ui,
    state: &mut AppState,
    pdf_sample: &str,
    font_bytes: Option<&[u8]>,
) {
    ui.separator();
    if let Some(bytes) = font_bytes
        && let Some(m) = inspect_sfnt_metrics(bytes)
    {
        ui.small(format!(
            "SFNT Metrics · UPM {} · Asc {} · Desc {} · Gap {} · {} glyphs · {}{}",
            m.units_per_em,
            m.ascender,
            m.descender,
            m.line_gap,
            m.glyph_count,
            if m.is_bold { "Bold " } else { "" },
            if m.is_italic { "Italic" } else { "Regular" },
        ));
    }
    ui.horizontal(|ui| {
        ui.small("Specimen:");
        ui.text_edit_singleline(&mut state.font_viewer_specimen);
        ui.add(egui::Slider::new(&mut state.font_viewer_size, 11.0..=38.0).suffix("pt"));
    });
    if !pdf_sample.is_empty() {
        ui.monospace(format!("PDF sample: {pdf_sample}"));
    }
    let text = if state.font_viewer_specimen.trim().is_empty() {
        "AaBbCcDdEeFfGg 0123456789 !?&%"
    } else {
        state.font_viewer_specimen.as_str()
    };
    let sample_short: String = text.chars().take(48).collect();
    for sz in [11.0_f32, 15.0, 20.0, state.font_viewer_size.clamp(12.0, 38.0)] {
        ui.horizontal(|ui| {
            ui.small(format!("{sz:.0}pt"));
            ui.label(egui::RichText::new(&sample_short).size(sz));
        });
    }
}

fn show_glyph_char_grid(
    ui: &mut egui::Ui,
    state: &mut AppState,
    chars: &[char],
    font_bytes: Option<&[u8]>,
    accent: egui::Color32,
) -> Option<char> {
    if chars.is_empty() {
        ui.weak("No embedded cmap glyphs available to display.");
        return None;
    }

    let sel_id = ui.scope_id().with("font_viewer_selected_glyph_char");
    let mut selected_ch: Option<char> = ui.data_mut(|d| d.get_temp::<char>(sel_id));
    if selected_ch.is_none() {
        selected_ch = chars.iter().copied().find(|c| !c.is_whitespace()).or_else(|| chars.first().copied());
    }

    // Selected glyph inspector card with direct SVG copy, save, and PDF insertion!
    if let Some(ch) = selected_ch {
        ui.separator();
        let glyph_svg = font_bytes.and_then(|b| extract_glyph_svg(b, ch));
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Selected Glyph '{}' (U+{:04X})", ch, ch as u32));
            if let Some(ref gs) = glyph_svg {
                ui.small(format!("GID #{} · Adv {}/{}", gs.glyph_id, gs.advance_width, gs.units_per_em));
                if small_icon_button(ui, IconKind::Copy, "Copy SVG", false, accent, "Copy glyph as clean vector <svg>").clicked() {
                    copy_text_to_clipboard(state, &gs.svg, &format!("glyph '{}' SVG", ch));
                }
                if ui.small_button("Copy Path d").on_hover_text("Copy raw SVG <path d=\"...\"> data").clicked() {
                    copy_text_to_clipboard(state, &gs.path_d, &format!("glyph '{}' SVG path", ch));
                }
                if ui.small_button("Save .svg...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("SVG", &["svg"])
                        .set_file_name(format!("glyph_U+{:04X}.svg", ch as u32))
                        .save_file()
                    {
                        let _ = std::fs::write(&path, &gs.svg);
                        state.log(format!("Saved glyph SVG to {}", path.display()));
                    }
                }
                if state.handle.is_some() && ui.small_button("Insert SVG on Page").clicked() {
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    let colored_svg = gs.svg.replace("fill=\"currentColor\"", "fill=\"#111827\"");
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        match add_svg_to_page(
                            doc,
                            page,
                            &colored_svg,
                            SvgPlacement {
                                x_pt: 96.0,
                                y_pt: 520.0,
                                width_pt: Some(72.0),
                                height_pt: Some(72.0),
                            },
                        ) {
                            Ok((w, h)) => state.commit_mutation(format!("Inserted glyph '{}' SVG ({w:.0}x{h:.0}pt)", ch), before),
                            Err(e) => state.log(format!("Insert glyph SVG failed: {e}")),
                        }
                    }
                }
            } else {
                ui.small("(Glyph outline SVG requires extractable SFNT font bytes)");
            }
        });
    }

    let mut clicked = None;
    let mut svg_copy_ch: Option<char> = None;
    let mut path_copy_ch: Option<char> = None;

    ui.separator();
    ui.strong(format!("Glyph Map ({} shown · right-click any glyph for SVG actions)", chars.len().min(320)));
    ui.horizontal_wrapped(|ui| {
        for &ch in chars.iter().take(320) {
            let txt = if ch == ' ' {
                "SP".to_string()
            } else {
                ch.to_string()
            };
            let is_sel = selected_ch == Some(ch);
            let resp = ui
                .add_sized(
                    [28.0, 28.0],
                    egui::Button::new(egui::RichText::new(txt).size(14.0)).selected(is_sel),
                )
                .on_hover_text(format!("'{}' U+{:04X} (click to inspect/copy · right-click for SVG)", ch, ch as u32));
            if resp.clicked() {
                ui.data_mut(|d| d.insert_temp(sel_id, ch));
                clicked = Some(ch);
            }
            resp.context_menu(|ui| {
                ui.small(format!("Glyph '{}' (U+{:04X})", ch, ch as u32));
                if ui.button("Copy Character").clicked() {
                    clicked = Some(ch);
                    ui.close();
                }
                if font_bytes.is_some() {
                    if ui.button("Copy Glyph as SVG").clicked() {
                        svg_copy_ch = Some(ch);
                        ui.close();
                    }
                    if ui.button("Copy SVG Path d").clicked() {
                        path_copy_ch = Some(ch);
                        ui.close();
                    }
                }
            });
            if resp.hovered() || is_sel {
                ui.painter().rect_stroke(
                    resp.rect,
                    2.0,
                    egui::Stroke::new(if is_sel { 1.5 } else { 1.0 }, accent),
                    egui::StrokeKind::Inside,
                );
            }
        }
    });

    if let Some(ch) = svg_copy_ch
        && let Some(bytes) = font_bytes
        && let Some(gs) = extract_glyph_svg(bytes, ch)
    {
        copy_text_to_clipboard(state, &gs.svg, &format!("glyph '{}' SVG", ch));
    }
    if let Some(ch) = path_copy_ch
        && let Some(bytes) = font_bytes
        && let Some(gs) = extract_glyph_svg(bytes, ch)
    {
        copy_text_to_clipboard(state, &gs.path_d, &format!("glyph '{}' SVG path", ch));
    }

    let _ = danger_icon_button;
    clicked
}

pub fn show_links_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("Open a PDF to inspect hyperlinks.");
        return;
    }
    state.ensure_panel_inspection_synced(false);

    ui.strong("Embed Link on Selected Object / Text / SVG");
    let has_sel = !state.active_selected_indices().is_empty();
    ui.horizontal(|ui| {
        ui.label("URI:");
        ui.text_edit_singleline(&mut state.link_uri_draft);
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new("Embed Link on Selection..."),
            )
            .on_disabled_hover_text("Select an object, text, or SVG on the canvas first")
            .clicked()
        {
            crate::app::open_add_link_for_selection(state);
        }
    });
    ui.separator();

    let links = state.page_links.clone();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, lk) in links.iter().enumerate() {
            ui.horizontal(|ui| {
                let desc = match &lk.target {
                    LinkTarget::Uri(u) => format!("[{i}] URI: {u}"),
                    LinkTarget::GoToPage(p) => format!("[{i}] Page {}", p + 1),
                    LinkTarget::Other(s) => format!("[{i}] {s}"),
                };
                if ui
                    .selectable_label(state.selected_link_idx == Some(i), desc)
                    .clicked()
                {
                    state.selected_link_idx = Some(i);
                    if let LinkTarget::Uri(u) = &lk.target {
                        state.link_uri_draft = u.clone();
                    }
                }
                if ui.small_button("Update URI").clicked() {
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    let uri = state.link_uri_draft.clone();
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        if update_link(doc, page, lk.object_id, None, Some(LinkTarget::Uri(uri.clone()))).is_ok() {
                            state.commit_mutation(format!("Updated link to {uri}"), before);
                            state.active_tool = ActiveTool::Select;
                        }
                    }
                }
                if ui.small_button("Delete").clicked() {
                    let before = state.snapshot_before_mutation();
                    let page = state.active_page;
                    if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                        if remove_link(doc, page, lk.object_id).unwrap_or(false) {
                            state.commit_mutation("Removed link", before);
                        }
                    }
                }
            });
        }
    });
}

pub fn show_sign_panel(ui: &mut egui::Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        ui.label("Signer Name:");
        ui.text_edit_singleline(&mut state.signer_name);
    });
    ui.horizontal(|ui| {
        ui.label("Typed Sig:");
        ui.text_edit_singleline(&mut state.typed_signature);
    });

    ui.label("Draw Freehand Signature:");
    let (pad_rect, pad_resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width().max(220.0), 110.0), egui::Sense::drag());
    let painter = ui.painter_at(pad_rect);
    painter.rect_filled(pad_rect, 2.0, egui::Color32::WHITE);
    painter.rect_stroke(
        pad_rect,
        2.0,
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );

    if pad_resp.dragged() {
        if let Some(pos) = pad_resp.interact_pointer_pos() {
            let nx = ((pos.x - pad_rect.min.x) / pad_rect.width()).clamp(0.0, 1.0);
            let ny = (1.0 - (pos.y - pad_rect.min.y) / pad_rect.height()).clamp(0.0, 1.0);
            state.cur_sig_stroke.push((nx, ny));
        }
    } else if !state.cur_sig_stroke.is_empty() {
        let finished = std::mem::take(&mut state.cur_sig_stroke);
        state.sig_strokes.push(finished);
    }

    let draw_stroke = |pts: &[(f32, f32)]| {
        if pts.len() < 2 {
            return;
        }
        let screen_pts: Vec<egui::Pos2> = pts
            .iter()
            .map(|&(nx, ny)| {
                egui::pos2(
                    pad_rect.min.x + nx * pad_rect.width(),
                    pad_rect.min.y + (1.0 - ny) * pad_rect.height(),
                )
            })
            .collect();
        painter.add(egui::Shape::line(
            screen_pts,
            egui::Stroke::new(2.0, egui::Color32::from_rgb(15, 40, 130)),
        ));
    };
    for s in &state.sig_strokes {
        draw_stroke(s);
    }
    draw_stroke(&state.cur_sig_stroke);

    ui.horizontal_wrapped(|ui| {
        if ui.button("Clear Pad").clicked() {
            state.sig_strokes.clear();
            state.cur_sig_stroke.clear();
        }
        if ui.button("Arm Click-to-Place Sign Tool").clicked() {
            state.active_tool = ActiveTool::Sign;
        }
        if ui.button("Place Stamp Now").clicked() && state.handle.is_some() {
            let before = state.snapshot_before_mutation();
            let page = state.active_page;
            let appearance = if !state.sig_strokes.is_empty() {
                SignatureAppearance::DrawnStrokes(state.sig_strokes.clone())
            } else {
                SignatureAppearance::TypedText {
                    text: state.typed_signature.clone(),
                    color_rgb: [15, 35, 115],
                }
            };
            let opts = SignatureOptions {
                signer_name: state.signer_name.clone(),
                ..Default::default()
            };
            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                if add_signature(doc, page, [72.0, 72.0, 180.0, 48.0], &appearance, &opts).is_ok() {
                    state.commit_mutation("Placed signature", before);
                    state.active_tool = ActiveTool::Select;
                }
            }
        }
    });
}

pub fn show_metadata_panel(ui: &mut egui::Ui, state: &mut AppState) {
    if state.handle.is_none() {
        ui.label("Open a PDF to edit metadata.");
        return;
    }
    state.ensure_panel_inspection_synced(false);
    let accent = crate::theme::to_color32(&state.theme.active.colors.accent);
    let active_path = state.active_file_path();

    egui::ScrollArea::vertical()
        .id_salt("metadata_full_scroll")
        .show(ui, |ui| {
            // 1. Size Summary & Quick OCR
            egui::Frame::NONE
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    let cur_opt = state.disk_file_size_bytes;
                    let pot_opt = state.potential_file_size_bytes();
                    let cur_str = cur_opt
                        .map(format_byte_size)
                        .unwrap_or_else(|| "Unsaved (in-memory)".into());
                    let pot_str = pot_opt
                        .map(format_byte_size)
                        .unwrap_or_else(|| "0 B".into());
                    let delta_str = match (cur_opt, pot_opt) {
                        (Some(c), Some(p)) => {
                            let diff = p as i64 - c as i64;
                            if diff > 0 {
                                format!("(+{})", format_byte_size(diff as u64))
                            } else if diff < 0 {
                                format!("(-{})", format_byte_size((-diff) as u64))
                            } else {
                                "(no change)".into()
                            }
                        }
                        _ => String::new(),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("File Size:");
                        ui.label(format!("Current: {cur_str}  ->  After Edits: {pot_str} {delta_str}"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        let can_ocr = !state.ocr_in_progress && state.page_count() > 0;
                        if ui
                            .add_enabled(can_ocr, egui::Button::new("OCR Scan Current Page"))
                            .clicked()
                        {
                            state.start_ocr_scan(vec![state.active_page], None);
                        }
                        if ui.button("Refresh Metadata").clicked() {
                            state.core_inspection_dirty = true;
                        }
                    });
                });

            ui.add_space(6.0);

            // 2. Filename, Owner & OS File Timestamps / Attributes
            egui::CollapsingHeader::new("File, Owner & OS Timestamps / Attributes")
                .default_open(true)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Filename:");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.filename_draft)
                                .desired_width((ui.available_width() - 160.0).max(120.0)),
                        );
                        if ui.button("Rename File").clicked() {
                            let next_name = state.filename_draft.clone();
                            state.rename_active_file(&next_name);
                        }
                    });
                    let mut pdf_owner = state.metadata.owner.clone().unwrap_or_default();
                    let os_owner = state
                        .os_file_props
                        .os_owner
                        .as_deref()
                        .unwrap_or("N/A (not on disk)");
                    ui.small(format!("OS / NTFS Owner: {os_owner}"));
                    ui.horizontal(|ui| {
                        ui.label("PDF Owner (/Owner & XMP):");
                        if ui.text_edit_singleline(&mut pdf_owner).changed() {
                            state.metadata.owner = (!pdf_owner.is_empty()).then_some(pdf_owner);
                        }
                    });

                    ui.add_enabled_ui(active_path.is_some(), |ui| {
                        ui.small("OS Filesystem Timestamps (YYYY-MM-DD HH:MM:SS local time):");
                        egui::Grid::new("os_dates_grid").num_columns(3).show(ui, |ui| {
                            ui.label("Date Created:");
                            ui.text_edit_singleline(&mut state.fs_created_draft);
                            if ui.small_button("Now").clicked() {
                                state.fs_created_draft = local_now_human();
                            }
                            ui.end_row();

                            ui.label("Date Modified:");
                            ui.text_edit_singleline(&mut state.fs_modified_draft);
                            if ui.small_button("Now").clicked() {
                                state.fs_modified_draft = local_now_human();
                            }
                            ui.end_row();

                            ui.label("Date Accessed:");
                            ui.text_edit_singleline(&mut state.fs_accessed_draft);
                            if ui.small_button("Now").clicked() {
                                state.fs_accessed_draft = local_now_human();
                            }
                            ui.end_row();
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Apply OS Timestamps").clicked() {
                                if let Some(fp) = &active_path {
                                    let c = parse_local_datetime_to_unix(&state.fs_created_draft);
                                    let m = parse_local_datetime_to_unix(&state.fs_modified_draft);
                                    let a = parse_local_datetime_to_unix(&state.fs_accessed_draft);
                                    match write_os_file_timestamps(fp, c, m, a) {
                                        Ok(()) => {
                                            state.core_inspection_dirty = true;
                                            state.log("Updated OS file Created/Modified/Accessed timestamps");
                                        }
                                        Err(e) => state.log(format!("OS timestamp update failed: {e}")),
                                    }
                                }
                            }
                        });

                        ui.horizontal_wrapped(|ui| {
                            ui.label("OS Attributes:");
                            ui.checkbox(&mut state.fs_readonly_draft, "Read-Only");
                            ui.checkbox(&mut state.fs_hidden_draft, "Hidden");
                            ui.checkbox(&mut state.fs_archive_draft, "Archive");
                            if ui.button("Apply OS Attributes").clicked() {
                                if let Some(fp) = &active_path {
                                    match write_os_file_attributes(
                                        fp,
                                        state.fs_readonly_draft,
                                        state.fs_hidden_draft,
                                        state.fs_archive_draft,
                                    ) {
                                        Ok(()) => {
                                            state.core_inspection_dirty = true;
                                            state.log("Updated OS file attributes");
                                        }
                                        Err(e) => state.log(format!("OS attribute update failed: {e}")),
                                    }
                                }
                            }
                        });
                    });
                });

            ui.add_space(6.0);

            // 3. PDF Info, XMP & Document Catalog Attributes
            egui::CollapsingHeader::new("PDF Metadata & Document Attributes")
                .default_open(true)
                .show(ui, |ui| {
                    let mut title = state.metadata.title.clone().unwrap_or_default();
                    let mut author = state.metadata.author.clone().unwrap_or_default();
                    let mut subject = state.metadata.subject.clone().unwrap_or_default();
                    let mut keywords = state.metadata.keywords.clone().unwrap_or_default();
                    let mut creator = state.metadata.creator.clone().unwrap_or_default();
                    let mut producer = state.metadata.producer.clone().unwrap_or_default();
                    let mut created_human = state
                        .metadata
                        .creation_date
                        .as_deref()
                        .map(format_pdf_date_human)
                        .unwrap_or_default();
                    let mut mod_human = state
                        .metadata
                        .mod_date
                        .as_deref()
                        .map(format_pdf_date_human)
                        .unwrap_or_default();

                    let mut changed = false;
                    let mut date_changed = false;
                    egui::Grid::new("meta_grid").num_columns(3).show(ui, |ui| {
                        ui.label("Title:");
                        changed |= ui.text_edit_singleline(&mut title).changed();
                        ui.label("");
                        ui.end_row();
                        ui.label("Author:");
                        changed |= ui.text_edit_singleline(&mut author).changed();
                        ui.label("");
                        ui.end_row();
                        ui.label("Subject:");
                        changed |= ui.text_edit_singleline(&mut subject).changed();
                        ui.label("");
                        ui.end_row();
                        ui.label("Keywords:");
                        changed |= ui.text_edit_singleline(&mut keywords).changed();
                        ui.label("");
                        ui.end_row();
                        ui.label("Creator:");
                        changed |= ui.text_edit_singleline(&mut creator).changed();
                        ui.label("");
                        ui.end_row();
                        ui.label("Producer:");
                        changed |= ui.text_edit_singleline(&mut producer).changed();
                        ui.label("");
                        ui.end_row();

                        ui.label("PDF Created:");
                        if ui.text_edit_singleline(&mut created_human).changed() {
                            date_changed = true;
                        }
                        if ui.small_button("Now").clicked() {
                            state.metadata.creation_date = Some(pdf_date_now());
                        }
                        ui.end_row();

                        ui.label("PDF Modified:");
                        if ui.text_edit_singleline(&mut mod_human).changed() {
                            date_changed = true;
                        }
                        if ui.small_button("Now").clicked() {
                            state.metadata.mod_date = Some(pdf_date_now());
                        }
                        ui.end_row();
                    });

                    if changed {
                        state.metadata.title = (!title.is_empty()).then_some(title);
                        state.metadata.author = (!author.is_empty()).then_some(author);
                        state.metadata.subject = (!subject.is_empty()).then_some(subject);
                        state.metadata.keywords = (!keywords.is_empty()).then_some(keywords);
                        state.metadata.creator = (!creator.is_empty()).then_some(creator);
                        state.metadata.producer = (!producer.is_empty()).then_some(producer);
                    }
                    if date_changed {
                        state.metadata.creation_date = if created_human.trim().is_empty() {
                            None
                        } else {
                            Some(human_to_pdf_date(&created_human))
                        };
                        state.metadata.mod_date = if mod_human.trim().is_empty() {
                            None
                        } else {
                            Some(human_to_pdf_date(&mod_human))
                        };
                    }

                    ui.separator();
                    ui.strong("PDF Catalog Attributes");
                    let mut lang = state.catalog_attrs.language.clone().unwrap_or_default();
                    let mut layout = state.catalog_attrs.page_layout.clone().unwrap_or_default();
                    let mut mode = state.catalog_attrs.page_mode.clone().unwrap_or_default();
                    let mut trapped = state.metadata.trapped.clone().unwrap_or_default();

                    egui::Grid::new("catalog_attrs_grid").num_columns(2).show(ui, |ui| {
                        ui.label("PDF Version:");
                        egui::ComboBox::from_id_salt("pdf_ver_combo")
                            .selected_text(if state.catalog_attrs.pdf_version.is_empty() {
                                "1.7"
                            } else {
                                state.catalog_attrs.pdf_version.as_str()
                            })
                            .show_ui(ui, |ui| {
                                for v in ["1.4", "1.5", "1.6", "1.7", "2.0"] {
                                    ui.selectable_value(
                                        &mut state.catalog_attrs.pdf_version,
                                        v.to_string(),
                                        v,
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("Language (/Lang):");
                        if ui.text_edit_singleline(&mut lang).changed() {
                            state.catalog_attrs.language =
                                (!lang.trim().is_empty()).then_some(lang);
                        }
                        ui.end_row();

                        ui.label("PageLayout:");
                        egui::ComboBox::from_id_salt("page_layout_combo")
                            .selected_text(if layout.is_empty() { "Default" } else { layout.as_str() })
                            .show_ui(ui, |ui| {
                                for opt in ["", "SinglePage", "OneColumn", "TwoColumnLeft", "TwoColumnRight"] {
                                    let lbl = if opt.is_empty() { "Default" } else { opt };
                                    if ui.selectable_value(&mut layout, opt.to_string(), lbl).clicked() {
                                        state.catalog_attrs.page_layout =
                                            (!layout.is_empty()).then_some(layout.clone());
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label("PageMode:");
                        egui::ComboBox::from_id_salt("page_mode_combo")
                            .selected_text(if mode.is_empty() { "Default" } else { mode.as_str() })
                            .show_ui(ui, |ui| {
                                for opt in ["", "UseNone", "UseOutlines", "UseThumbs", "FullScreen"] {
                                    let lbl = if opt.is_empty() { "Default" } else { opt };
                                    if ui.selectable_value(&mut mode, opt.to_string(), lbl).clicked() {
                                        state.catalog_attrs.page_mode =
                                            (!mode.is_empty()).then_some(mode.clone());
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label("Trapped:");
                        egui::ComboBox::from_id_salt("trapped_combo")
                            .selected_text(if trapped.is_empty() { "Unset" } else { trapped.as_str() })
                            .show_ui(ui, |ui| {
                                for opt in ["", "True", "False", "Unknown"] {
                                    let lbl = if opt.is_empty() { "Unset" } else { opt };
                                    if ui.selectable_value(&mut trapped, opt.to_string(), lbl).clicked() {
                                        state.metadata.trapped =
                                            (!trapped.is_empty()).then_some(trapped.clone());
                                    }
                                }
                            });
                        ui.end_row();
                    });

                    if ui.button("Apply PDF Metadata & Attributes (Info + XMP + Catalog)").clicked() {
                        let before = state.snapshot_before_mutation();
                        let meta = state.metadata.clone();
                        let attrs = state.catalog_attrs.clone();
                        if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                            let r1 = write_metadata(doc, &meta);
                            let r2 = write_catalog_attributes(doc, &attrs);
                            if r1.is_ok() && r2.is_ok() {
                                state.commit_mutation("Updated PDF metadata & catalog attributes", before);
                            } else {
                                state.log("Metadata/catalog update failed");
                            }
                        }
                    }
                });

            ui.add_space(6.0);

            // 4. Digital Signatures & Catalog Signature Policy (/Perms /DocMDP)
            egui::CollapsingHeader::new("Digital Signatures & Catalog Signature (/Perms)")
                .default_open(true)
                .show(ui, |ui| {
                    ui.strong("Catalog Signature Policy (/Perms /DocMDP & SigFlags)");
                    let mdp_label = match state.catalog_sig_perms.doc_mdp_access_permissions {
                        None => "None (Unrestricted)",
                        Some(1) => "P=1: No changes permitted",
                        Some(2) => "P=2: Form fill & signing allowed",
                        Some(3) => "P=3: Annotations, forms & signing allowed",
                        Some(other) => {
                            let _ = other;
                            "Custom DocMDP"
                        }
                    };
                    egui::Grid::new("catalog_sig_grid").num_columns(2).show(ui, |ui| {
                        ui.label("DocMDP Policy:");
                        egui::ComboBox::from_id_salt("docmdp_combo")
                            .selected_text(mdp_label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut state.catalog_sig_perms.doc_mdp_access_permissions,
                                    None,
                                    "None (Unrestricted)",
                                );
                                ui.selectable_value(
                                    &mut state.catalog_sig_perms.doc_mdp_access_permissions,
                                    Some(1),
                                    "P=1: No changes permitted",
                                );
                                ui.selectable_value(
                                    &mut state.catalog_sig_perms.doc_mdp_access_permissions,
                                    Some(2),
                                    "P=2: Form fill & signing allowed",
                                );
                                ui.selectable_value(
                                    &mut state.catalog_sig_perms.doc_mdp_access_permissions,
                                    Some(3),
                                    "P=3: Annotations, forms & signing allowed",
                                );
                            });
                        ui.end_row();

                        ui.label("AcroForm SigFlags:");
                        let sf_lbl = match state.catalog_sig_perms.sig_flags {
                            1 => "1 (SignaturesExist)",
                            3 => "3 (SignaturesExist + AppendOnly)",
                            _ => "0 (None)",
                        };
                        egui::ComboBox::from_id_salt("sigflags_combo")
                            .selected_text(sf_lbl)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.catalog_sig_perms.sig_flags, 0, "0 (None)");
                                ui.selectable_value(&mut state.catalog_sig_perms.sig_flags, 1, "1 (SignaturesExist)");
                                ui.selectable_value(
                                    &mut state.catalog_sig_perms.sig_flags,
                                    3,
                                    "3 (SignaturesExist + AppendOnly)",
                                );
                            });
                        ui.end_row();
                    });
                    if state.catalog_sig_perms.has_ur3 {
                        ui.small("Catalog includes /UR3 usage rights dictionary.");
                    }
                    if ui.button("Apply Catalog Signature Policy").clicked() {
                        let before = state.snapshot_before_mutation();
                        let doc_mdp = state.catalog_sig_perms.doc_mdp_access_permissions;
                        let sig_flags = state.catalog_sig_perms.sig_flags;
                        if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                            match write_catalog_signature_perms(doc, doc_mdp, Some(sig_flags)) {
                                Ok(()) => state.commit_mutation("Updated catalog signature permissions", before),
                                Err(e) => state.log(format!("Catalog signature update failed: {e}")),
                            }
                        }
                    }

                    ui.separator();
                    ui.strong(format!(
                        "Embedded Digital Signatures ({})",
                        state.digital_signatures.len()
                    ));
                    if state.digital_signatures.is_empty() {
                        ui.small("No /FT /Sig signature fields found in AcroForm.");
                        if ui.small_button("Open Sign Panel to Add Signature...").clicked() {
                            state.focus_panel(pede_ef_plugin_api::PanelId::Sign);
                        }
                    } else {
                        let mut save_sig_idx: Option<usize> = None;
                        let mut remove_sig_id: Option<(u32, u16)> = None;
                        for (idx, sig) in state.digital_signatures.iter_mut().enumerate() {
                            egui::Frame::NONE
                                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                                .inner_margin(5.0)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.strong(&sig.field_name);
                                        if sig.has_crypto_bytes || sig.byte_range.is_some() {
                                            ui.colored_label(accent, "[Signed PKCS#7 / ByteRange]");
                                        } else {
                                            ui.small("[Visual / Unsigned Sig Field]");
                                        }
                                        if let Some(sf) = &sig.sub_filter {
                                            ui.small(sf);
                                        }
                                    });
                                    if let Some(m) = &sig.signing_time {
                                        ui.small(format!("Signing Time: {}", format_pdf_date_human(m)));
                                    }
                                    let mut signer = sig.signer_name.clone().unwrap_or_default();
                                    let mut reason = sig.reason.clone().unwrap_or_default();
                                    let mut loc = sig.location.clone().unwrap_or_default();
                                    let mut contact = sig.contact_info.clone().unwrap_or_default();
                                    egui::Grid::new(format!("sig_edit_{idx}")).num_columns(2).show(ui, |ui| {
                                        ui.label("Signer:");
                                        if ui.text_edit_singleline(&mut signer).changed() {
                                            sig.signer_name = (!signer.is_empty()).then_some(signer);
                                        }
                                        ui.end_row();
                                        ui.label("Reason:");
                                        if ui.text_edit_singleline(&mut reason).changed() {
                                            sig.reason = (!reason.is_empty()).then_some(reason);
                                        }
                                        ui.end_row();
                                        ui.label("Location:");
                                        if ui.text_edit_singleline(&mut loc).changed() {
                                            sig.location = (!loc.is_empty()).then_some(loc);
                                        }
                                        ui.end_row();
                                        ui.label("Contact:");
                                        if ui.text_edit_singleline(&mut contact).changed() {
                                            sig.contact_info = (!contact.is_empty()).then_some(contact);
                                        }
                                        ui.end_row();
                                    });
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Save Sig Metadata").clicked() {
                                            save_sig_idx = Some(idx);
                                        }
                                        if ui.small_button("Remove Signature").clicked() {
                                            remove_sig_id = Some(sig.field_object_id);
                                        }
                                    });
                                });
                            ui.add_space(4.0);
                        }
                        if let Some(idx) = save_sig_idx {
                            if let Some(sig) = state.digital_signatures.get(idx).cloned() {
                                let before = state.snapshot_before_mutation();
                                if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                                    if update_signature_metadata(
                                        doc,
                                        sig.field_object_id,
                                        sig.signer_name.as_deref(),
                                        sig.reason.as_deref(),
                                        sig.location.as_deref(),
                                        sig.contact_info.as_deref(),
                                    )
                                    .is_ok()
                                    {
                                        state.commit_mutation(
                                            format!("Updated signature '{}'", sig.field_name),
                                            before,
                                        );
                                    }
                                }
                            }
                        }
                        if let Some(fid) = remove_sig_id {
                            let before = state.snapshot_before_mutation();
                            if let Some(doc) = state.handle.as_mut().and_then(|h| h.doc_mut()) {
                                if remove_digital_signature(doc, fid).unwrap_or(false) {
                                    state.commit_mutation("Removed digital signature field", before);
                                }
                            }
                        }
                    }
                });

            ui.add_space(6.0);

            // 5. Previous Versions & Safe Project Snapshots
            egui::CollapsingHeader::new("Previous Versions & Snapshots")
                .default_open(true)
                .show(ui, |ui| {
                    let revs = state.previous_versions.clone();
                    if revs.len() <= 1 {
                        ui.small("No prior incremental PDF revisions (%%EOF) found in this document.");
                    } else {
                        ui.small(format!(
                            "Detected {} incremental %%EOF revisions in the PDF stream:",
                            revs.len()
                        ));
                        for rev in &revs {
                            ui.horizontal_wrapped(|ui| {
                                let status = if rev.is_current { "Current" } else { "Historical" };
                                ui.monospace(format!(
                                    "Rev #{:<2} · {:>9} · [{}]",
                                    rev.revision_number,
                                    format_byte_size(rev.size_bytes),
                                    status
                                ));
                                if !rev.is_current {
                                    if ui.small_button("Open in New Tab").clicked() {
                                        if let Some(raw) = state.raw_revision_source_bytes() {
                                            let rev_bytes = extract_pdf_revision_bytes(&raw, rev.byte_end_offset);
                                            if let Ok(mut h) = PdfDocumentHandle::from_bytes(rev_bytes, None) {
                                                let _ = h.ensure_loaded_doc();
                                                h.refresh_pages();
                                                state.new_empty_tab();
                                                state.install_handle(
                                                    h,
                                                    format!("Opened historical revision #{}", rev.revision_number),
                                                );
                                                state.tabs[state.active_tab_idx].title =
                                                    format!("Rev-{}.pdf", rev.revision_number);
                                            }
                                        }
                                    }
                                    if ui.small_button("Export Revision...").clicked() {
                                        if let Some(raw) = state.raw_revision_source_bytes() {
                                            let rev_bytes = extract_pdf_revision_bytes(&raw, rev.byte_end_offset);
                                            if let Some(dest) = rfd::FileDialog::new()
                                                .add_filter("PDF", &["pdf"])
                                                .set_file_name(&format!("revision_{}.pdf", rev.revision_number))
                                                .save_file()
                                            {
                                                let _ = atomic_write(&dest, &rev_bytes);
                                                state.log(format!(
                                                    "Exported revision #{} to {}",
                                                    rev.revision_number,
                                                    dest.display()
                                                ));
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    }

                    if let Some(proj) = &state.project {
                        ui.separator();
                        ui.small(format!(
                            ".pedeef Safe Project: {} WAL ops | working snapshot: {}",
                            proj.manifest.op_count,
                            if proj.manifest.has_working_snapshot { "yes" } else { "no" }
                        ));
                    }
                    let _ = save_document_to_bytes;
                });
        });
}
