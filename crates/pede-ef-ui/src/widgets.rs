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
