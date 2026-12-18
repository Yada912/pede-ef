use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Sense, Stroke, Vec2};

/// Evaluate an arithmetic expression (`+`, `-`, `*`, `/`, unary `-`, parentheses).
/// Allows users to type equations directly into Figma-style inspector boxes (e.g. `595/2`, `(100+40)*1.5`).
pub fn eval_math_expr(input: &str) -> Option<f64> {
    let clean = input.trim();
    if clean.is_empty() {
        return None;
    }
    let bytes = clean.as_bytes();
    let mut pos = 0usize;
    let val = parse_expr(bytes, &mut pos)?;
    skip_ws(bytes, &mut pos);
    if pos == bytes.len() && val.is_finite() {
        Some(val)
    } else {
        None
    }
}

fn skip_ws(b: &[u8], pos: &mut usize) {
    while *pos < b.len() && b[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_expr(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut v = parse_term(b, pos)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'+' => {
                *pos += 1;
                v += parse_term(b, pos)?;
            }
            b'-' => {
                *pos += 1;
                v -= parse_term(b, pos)?;
            }
            _ => break,
        }
    }
    Some(v)
}

fn parse_term(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut v = parse_factor(b, pos)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'*' => {
                *pos += 1;
                v *= parse_factor(b, pos)?;
            }
            b'/' => {
                *pos += 1;
                let rhs = parse_factor(b, pos)?;
                if rhs.abs() < 1e-12 {
                    return None;
                }
                v /= rhs;
            }
            _ => break,
        }
    }
    Some(v)
}

fn parse_factor(b: &[u8], pos: &mut usize) -> Option<f64> {
    skip_ws(b, pos);
    if *pos >= b.len() {
        return None;
    }
    match b[*pos] {
        b'-' => {
            *pos += 1;
            Some(-parse_factor(b, pos)?)
        }
        b'+' => {
            *pos += 1;
            parse_factor(b, pos)
        }
        b'(' => {
            *pos += 1;
            let inner = parse_expr(b, pos)?;
            skip_ws(b, pos);
            if *pos < b.len() && b[*pos] == b')' {
                *pos += 1;
                Some(inner)
            } else {
                None
            }
        }
        _ => {
            let start = *pos;
            let mut seen_digit = false;
            let mut seen_dot = false;
            while *pos < b.len() {
                let c = b[*pos];
                if c.is_ascii_digit() {
                    seen_digit = true;
                    *pos += 1;
                } else if c == b'.' && !seen_dot {
                    seen_dot = true;
                    *pos += 1;
                } else {
                    break;
                }
            }
            if !seen_digit {
                return None;
            }
            let s = std::str::from_utf8(&b[start..*pos]).ok()?;
            s.parse::<f64>().ok()
        }
    }
}

/// Figma-style property box:
/// - Left label/icon handle (`prefix`): drag left/right or up/down to scrub value continuously
/// - Right editable input: click to type a number or math equation (e.g. `595/2`, `100+25`)
#[allow(clippy::too_many_arguments)]
pub fn figma_number_field(
    ui: &mut egui::Ui,
    id: egui::Id,
    prefix: &str,
    value: f64,
    suffix: &str,
    min: f64,
    max: f64,
    step: f64,
) -> Option<f64> {
    let mut updated: Option<f64> = None;
    let edit_id = id.with("edit");
    let has_focus = ui.ctx().memory(|m| m.has_focus(edit_id));
    let mut buf = if has_focus {
        ui.data(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| format_num(value, suffix))
    } else {
        format_num(value, suffix)
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let label_size = Vec2::new(22.0, ui.spacing().interact_size.y.max(22.0));
        let (lbl_rect, lbl_resp) = ui.allocate_exact_size(label_size, Sense::drag());
        if lbl_resp.hovered() || lbl_resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        let accent = ui.visuals().selection.stroke.color;
        let lbl_fill = if lbl_resp.dragged() {
            accent.linear_multiply(0.28)
        } else if lbl_resp.hovered() {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        ui.painter()
            .rect_filled(lbl_rect, CornerRadius::same(3), lbl_fill);
        ui.painter().text(
            lbl_rect.center(),
            egui::Align2::CENTER_CENTER,
            prefix,
            egui::FontId::monospace(11.0),
            if lbl_resp.hovered() || lbl_resp.dragged() {
                accent
            } else {
                ui.visuals().weak_text_color()
            },
        );
        let _ = lbl_resp.clone().on_hover_text("Drag left/right/up/down to scrub (Shift=10x, Alt=0.1x)");

        if lbl_resp.dragged() {
            let delta = lbl_resp.drag_delta();
            let raw = (delta.x - delta.y) as f64;
            if raw.abs() > 0.01 {
                let mult = ui.ctx().input(|i| {
                    if i.modifiers.shift {
                        10.0
                    } else if i.modifiers.alt {
                        0.1
                    } else {
                        1.0
                    }
                });
                let next = (value + raw * step * mult).clamp(min, max);
                updated = Some(next);
            }
        }

        let te_resp = ui.add(
            egui::TextEdit::singleline(&mut buf)
                .id(edit_id)
                .desired_width((ui.available_width() - 4.0).clamp(52.0, 96.0)),
        );

        if te_resp.gained_focus() {
            ui.data_mut(|d| d.insert_temp(id, format_plain(value)));
        } else if te_resp.changed() {
            ui.data_mut(|d| d.insert_temp(id, buf.clone()));
        }

        let enter = te_resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if enter || te_resp.lost_focus() {
            let stripped = buf
                .trim()
                .trim_end_matches(suffix)
                .trim_end_matches("pt")
                .trim_end_matches('°')
                .trim_end_matches('%')
                .trim();
            if let Some(evaled) = eval_math_expr(stripped) {
                let clamped = evaled.clamp(min, max);
                if (clamped - value).abs() > 1e-4 {
                    updated = Some(clamped);
                }
            }
            ui.data_mut(|d| d.remove::<String>(id));
            if enter {
                te_resp.surrender_focus();
            }
        }
    });

    updated
}

fn format_num(v: f64, suffix: &str) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{:.0}{}", v, suffix)
    } else {
        format!("{:.1}{}", v, suffix)
    }
}

fn format_plain(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{:.0}", v)
    } else {
        format!("{:.2}", v)
    }
}

/// Immediate-mode drag-and-drop highlight overlay (no animations).
pub fn draw_drop_overlay(
    ui: &egui::Ui,
    rect: egui::Rect,
    accent: Color32,
    headline: &str,
    subtext: &str,
) {
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), accent.linear_multiply(0.16));
    p.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(6),
        Stroke::new(2.0, accent),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center() - Vec2::new(0.0, 9.0),
        egui::Align2::CENTER_CENTER,
        headline,
        egui::FontId::proportional(14.0),
        accent,
    );
    if !subtext.is_empty() {
        p.text(
            rect.center() + Vec2::new(0.0, 11.0),
            egui::Align2::CENTER_CENTER,
            subtext,
            egui::FontId::proportional(11.0),
            ui.visuals().text_color(),
        );
    }
}

/// Unified section card chrome used across all panels for consistent spacing, surface opacity, and borders.
pub fn panel_section_card(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let fill = ui.visuals().widgets.noninteractive.bg_fill;
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let rounding = ui.visuals().widgets.noninteractive.corner_radius;
    egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(rounding)
        .inner_margin(egui::Margin::symmetric(8, 7))
        .show(ui, |ui| {
            if !title.is_empty() {
                ui.label(egui::RichText::new(title).strong());
                ui.add_space(2.0);
            }
            add_contents(ui);
        });
    ui.add_space(4.0);
}

/// Unified compact action bar at the top of panels.
pub fn panel_toolbar_bar(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let fill = ui.visuals().faint_bg_color;
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let rounding = ui.visuals().widgets.noninteractive.corner_radius;
    egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(rounding)
        .inner_margin(egui::Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                add_contents(ui);
            });
        });
    ui.add_space(4.0);
}

/// Unified centered empty state callout when a panel has no active data yet.
pub fn panel_empty_state(ui: &mut egui::Ui, headline: &str, hint: &str) {
    panel_section_card(ui, "", |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.strong(headline);
            if !hint.is_empty() {
                ui.small(hint);
            }
            ui.add_space(8.0);
        });
    });
}

/// Unified small muted subsection label.
pub fn panel_sub_header(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).small().weak());
}

#[cfg(test)]
mod tests {
    use super::eval_math_expr;

    #[test]
    fn math_expression_evaluator_handles_arithmetic() {
        assert_eq!(eval_math_expr("42"), Some(42.0));
        assert_eq!(eval_math_expr("595 / 2"), Some(297.5));
        assert_eq!(eval_math_expr("100 + 25 * 2"), Some(150.0));
        assert_eq!(eval_math_expr("(100 + 25) * 2"), Some(250.0));
        assert_eq!(eval_math_expr("-12.5 + 2.5"), Some(-10.0));
        assert_eq!(eval_math_expr("10 / 0"), None);
        assert_eq!(eval_math_expr("not_math"), None);
    }
}

/// Font choice returned by [`show_grouped_font_picker`].
#[derive(Debug, Clone)]
pub struct PickedFontChoice {
    pub family: String,
    pub style_label: String,
    pub ttf_bytes: Option<Vec<u8>>,
    pub atlas_id: Option<u64>,
}

/// Grouped, searchable, style-expandable font picker separating:
/// 1) Document Fonts, 2) Scanned & Generated Fonts, and 3) Machine / System Fonts.
pub fn show_grouped_font_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    state: &mut crate::state::AppState,
    selected_label: &str,
) -> Option<PickedFontChoice> {
    state.ensure_panel_inspection_synced(true);
    let mut picked: Option<PickedFontChoice> = None;

    ui.horizontal(|ui| {
        ui.small("Filter:");
        ui.add(
            egui::TextEdit::singleline(&mut state.text_font_search)
                .desired_width((ui.available_width() - 48.0).clamp(90.0, 200.0))
                .hint_text("Search document / scan / system fonts..."),
        );
    });
    let q = state.text_font_search.trim().to_ascii_lowercase();

    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(selected_label)
        .width(ui.available_width().clamp(140.0, 260.0))
        .show_ui(ui, |ui| {
            // 1. Document Fonts (with standard PDF bases + inspected PDF fonts)
            ui.strong("Document Fonts");
            for std_f in ["Helvetica", "Times-Roman", "Courier"] {
                if q.is_empty() || std_f.to_ascii_lowercase().contains(&q) {
                    if ui.selectable_label(selected_label == std_f, std_f).clicked() {
                        picked = Some(PickedFontChoice {
                            family: std_f.to_string(),
                            style_label: "Regular".into(),
                            ttf_bytes: None,
                            atlas_id: None,
                        });
                    }
                }
            }
            for df in state.doc_fonts.clone() {
                if !q.is_empty() && !df.clean_name.to_ascii_lowercase().contains(&q) {
                    continue;
                }
                let tag = if df.embedded_stream_id.is_some() {
                    format!("{} [Embedded]", df.clean_name)
                } else {
                    df.clean_name.clone()
                };
                if ui
                    .selectable_label(selected_label == df.clean_name, &tag)
                    .clicked()
                {
                    let bytes = state.handle.as_ref().and_then(|h| h.doc()).and_then(|doc| {
                        pede_ef_core::ops::fonts::extract_font_binary(doc, &df)
                            .ok()
                            .map(|(bytes, _)| bytes)
                    });
                    picked = Some(PickedFontChoice {
                        family: df.clean_name.clone(),
                        style_label: df.subtype.clone(),
                        ttf_bytes: bytes,
                        atlas_id: None,
                    });
                }
            }

            // 2. Scanned & Generated Fonts (Vector TTF + Cropped Glyph Atlases)
            if !state.generated_vector_fonts.is_empty()
                || !state.glyph_atlases.is_empty()
                || state.ocr_generated_ttf.is_some()
                || !state.ocr_suggested_fonts.is_empty()
            {
                ui.separator();
                ui.strong("Scanned & Generated Fonts");
                for gf in state.generated_vector_fonts.clone() {
                    if !q.is_empty() && !gf.name.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    let badge = if gf.from_vectors { "Vector TTF" } else { "Scan TTF" };
                    let lbl = format!("{} [{badge}, {} glyphs]", gf.name, gf.chars.len());
                    if ui.selectable_label(selected_label == gf.name, lbl).clicked() {
                        picked = Some(PickedFontChoice {
                            family: gf.name.clone(),
                            style_label: badge.into(),
                            ttf_bytes: Some(gf.ttf_bytes),
                            atlas_id: None,
                        });
                    }
                }
                if state.generated_vector_fonts.is_empty()
                    && let Some(ttf) = state.ocr_generated_ttf.clone()
                {
                    let lbl = format!("PedeEfScanned [Scan TTF, {} glyphs]", state.ocr_generated_chars.len());
                    if ui.selectable_label(false, lbl).clicked() {
                        picked = Some(PickedFontChoice {
                            family: "PedeEfScanned".into(),
                            style_label: "Scan TTF".into(),
                            ttf_bytes: Some(ttf),
                            atlas_id: None,
                        });
                    }
                }
                for at in state.glyph_atlases.clone() {
                    if !q.is_empty() && !at.name.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    let lbl = format!("{} [Cropped Atlas, {} glyphs]", at.name, at.glyphs.len());
                    if ui.selectable_label(false, lbl).clicked() {
                        picked = Some(PickedFontChoice {
                            family: at.name.clone(),
                            style_label: "Cropped Atlas".into(),
                            ttf_bytes: None,
                            atlas_id: Some(at.id),
                        });
                    }
                }
                for fam in state.ocr_suggested_fonts.clone() {
                    if !q.is_empty() && !fam.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    let lbl = format!("{fam} [OCR Closest Match]");
                    if ui.selectable_label(selected_label == fam, lbl).clicked() {
                        let bytes = state.theme.load_family_bytes(&fam, false, false);
                        picked = Some(PickedFontChoice {
                            family: fam,
                            style_label: "Closest Match".into(),
                            ttf_bytes: bytes,
                            atlas_id: None,
                        });
                    }
                }
            }

            // 3. Machine / System Fonts (expandable by style/weight variants)
            ui.separator();
            ui.strong("Machine / System Fonts");
            let styles_snapshot: Vec<(String, Vec<crate::theme::SystemFontStyle>)> = state
                .theme
                .system_font_styles
                .iter()
                .filter(|(fam, _)| q.is_empty() || fam.to_ascii_lowercase().contains(&q))
                .take(45)
                .map(|(f, s)| (f.clone(), s.clone()))
                .collect();

            for (fam, styles) in styles_snapshot {
                if styles.len() <= 1 {
                    let st = styles.first();
                    let style_lbl = st.map(|s| s.style_label.as_str()).unwrap_or("Regular");
                    if ui.selectable_label(selected_label == fam, &fam).clicked() {
                        let bytes = st.and_then(|s| state.theme.load_face_bytes(s.face_id));
                        picked = Some(PickedFontChoice {
                            family: fam,
                            style_label: style_lbl.to_string(),
                            ttf_bytes: bytes,
                            atlas_id: None,
                        });
                    }
                } else {
                    ui.collapsing(format!("{fam} ({} styles)", styles.len()), |ui| {
                        for st in &styles {
                            let full_name = if st.style_label == "Regular" {
                                fam.clone()
                            } else {
                                format!("{fam}-{}", st.style_label.replace(' ', ""))
                            };
                            if ui
                                .selectable_label(selected_label == full_name, &st.style_label)
                                .clicked()
                            {
                                let bytes = state.theme.load_face_bytes(st.face_id);
                                picked = Some(PickedFontChoice {
                                    family: full_name,
                                    style_label: st.style_label.clone(),
                                    ttf_bytes: bytes,
                                    atlas_id: None,
                                });
                            }
                        }
                    });
                }
            }
        });

    picked
}
