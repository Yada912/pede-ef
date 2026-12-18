//! Mathematical formula extraction, structural super/subscript & stacked-fraction
//! reconstruction, and multi-format export (LaTeX, MathML, Unicode, AsciiMath, Typst, Plain, SVG).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormulaSpan {
    pub text: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub font_size_pt: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FormulaFormat {
    #[default]
    Latex,
    MathMl,
    Unicode,
    AsciiMath,
    Typst,
    PlainText,
    Svg,
}

impl FormulaFormat {
    pub fn all() -> &'static [FormulaFormat] {
        &[
            FormulaFormat::Latex,
            FormulaFormat::MathMl,
            FormulaFormat::Unicode,
            FormulaFormat::AsciiMath,
            FormulaFormat::Typst,
            FormulaFormat::PlainText,
            FormulaFormat::Svg,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            FormulaFormat::Latex => "LaTeX",
            FormulaFormat::MathMl => "MathML",
            FormulaFormat::Unicode => "Unicode Math",
            FormulaFormat::AsciiMath => "AsciiMath",
            FormulaFormat::Typst => "Typst",
            FormulaFormat::PlainText => "Plain Text",
            FormulaFormat::Svg => "SVG",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            FormulaFormat::Latex => "tex",
            FormulaFormat::MathMl => "mml",
            FormulaFormat::Unicode | FormulaFormat::AsciiMath | FormulaFormat::PlainText => "txt",
            FormulaFormat::Typst => "typ",
            FormulaFormat::Svg => "svg",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedFormula {
    pub id: u64,
    pub title: String,
    pub page_index: usize,
    pub region_pt: [f64; 4],
    pub latex: String,
    pub raw_text: String,
}

fn spans_intersect_region(span: &FormulaSpan, r: [f64; 4]) -> bool {
    let min_x = r[0].min(r[0] + r[2]);
    let max_x = r[0].max(r[0] + r[2]);
    let min_y = r[1].min(r[1] + r[3]);
    let max_y = r[1].max(r[1] + r[3]);
    let sx0 = span.x_pt;
    let sx1 = span.x_pt + span.width_pt.max(1.0);
    let sy0 = span.y_pt;
    let sy1 = span.y_pt + span.height_pt.max(1.0);
    sx1 >= min_x && sx0 <= max_x && sy1 >= min_y && sy0 <= max_y
}

fn looks_like_math_text(s: &str) -> bool {
    let math_chars = [
        '=', '+', '−', '×', '÷', '±', '≈', '≠', '≤', '≥', '<', '>', '∑', '∏', '∫', '√', '∞',
        '∂', '∇', '∈', '∉', '∀', '∃', '∩', '∪', '⊂', '⊃', 'α', 'β', 'γ', 'δ', 'ε', 'θ', 'λ',
        'μ', 'π', 'ρ', 'σ', 'τ', 'φ', 'ω', 'Δ', 'Θ', 'Λ', 'Π', 'Σ', 'Φ', 'Ω', '^', '_',
    ];
    s.chars().any(|c| math_chars.contains(&c))
}

fn normalize_unicode_to_latex_tokens(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            'α' => out.push_str("\\alpha "),
            'β' => out.push_str("\\beta "),
            'γ' => out.push_str("\\gamma "),
            'δ' => out.push_str("\\delta "),
            'ε' => out.push_str("\\epsilon "),
            'θ' => out.push_str("\\theta "),
            'λ' => out.push_str("\\lambda "),
            'μ' => out.push_str("\\mu "),
            'π' => out.push_str("\\pi "),
            'ρ' => out.push_str("\\rho "),
            'σ' => out.push_str("\\sigma "),
            'τ' => out.push_str("\\tau "),
            'φ' => out.push_str("\\phi "),
            'ω' => out.push_str("\\omega "),
            'Δ' => out.push_str("\\Delta "),
            'Θ' => out.push_str("\\Theta "),
            'Λ' => out.push_str("\\Lambda "),
            'Π' => out.push_str("\\Pi "),
            'Σ' => out.push_str("\\Sigma "),
            'Φ' => out.push_str("\\Phi "),
            'Ω' => out.push_str("\\Omega "),
            '∑' => out.push_str("\\sum "),
            '∏' => out.push_str("\\prod "),
            '∫' => out.push_str("\\int "),
            '√' => out.push_str("\\sqrt"),
            '∞' => out.push_str("\\infty "),
            '∂' => out.push_str("\\partial "),
            '∇' => out.push_str("\\nabla "),
            '±' => out.push_str("\\pm "),
            '×' => out.push_str("\\times "),
            '÷' => out.push_str("\\div "),
            '≤' => out.push_str("\\le "),
            '≥' => out.push_str("\\ge "),
            '≠' => out.push_str("\\neq "),
            '≈' => out.push_str("\\approx "),
            '→' => out.push_str("\\to "),
            '∈' => out.push_str("\\in "),
            '−' => out.push('-'),
            other => out.push(other),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reconstructs LaTeX from geometrically positioned `FormulaSpan` tokens
/// (detecting stacked numerator/denominator pairs, superscripts, and subscripts).
pub fn reconstruct_latex_from_spans(spans: &[FormulaSpan]) -> String {
    let mut items: Vec<FormulaSpan> = spans
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .cloned()
        .collect();
    if items.is_empty() {
        return String::new();
    }
    items.sort_by(|a, b| {
        a.x_pt
            .partial_cmp(&b.x_pt)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.y_pt.partial_cmp(&a.y_pt).unwrap_or(std::cmp::Ordering::Equal))
    });

    // Baseline is median Y of full-size tokens
    let max_fs = items
        .iter()
        .map(|s| s.font_size_pt.max(6.0))
        .fold(0.0_f64, f64::max);
    let mut baseline_ys: Vec<f64> = items
        .iter()
        .filter(|s| s.font_size_pt >= max_fs * 0.72)
        .map(|s| s.y_pt)
        .collect();
    if baseline_ys.is_empty() {
        baseline_ys = items.iter().map(|s| s.y_pt).collect();
    }
    baseline_ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let baseline_y = baseline_ys[baseline_ys.len() / 2];

    let mut used = vec![false; items.len()];
    let mut tokens: Vec<String> = Vec::new();

    for i in 0..items.len() {
        if used[i] {
            continue;
        }
        let a = &items[i];
        // Look for a stacked fraction pair (two horizontally overlapping tokens where one sits clearly above the other)
        let mut stacked_partner: Option<usize> = None;
        for j in (i + 1)..items.len() {
            if used[j] {
                continue;
            }
            let b = &items[j];
            let ax0 = a.x_pt;
            let ax1 = a.x_pt + a.width_pt.max(4.0);
            let bx0 = b.x_pt;
            let bx1 = b.x_pt + b.width_pt.max(4.0);
            let horiz_overlap = ax1.min(bx1) - ax0.max(bx0);
            let dy = (a.y_pt - b.y_pt).abs();
            if horiz_overlap > 1.5 && dy >= (max_fs * 0.55).max(5.0) {
                stacked_partner = Some(j);
                break;
            }
        }

        if let Some(j) = stacked_partner {
            used[i] = true;
            used[j] = true;
            let b = &items[j];
            let (num, den) = if a.y_pt >= b.y_pt { (a, b) } else { (b, a) };
            tokens.push(format!(
                "\\frac{{{}}}{{{}}}",
                normalize_unicode_to_latex_tokens(num.text.trim()),
                normalize_unicode_to_latex_tokens(den.text.trim())
            ));
            continue;
        }

        used[i] = true;
        let tex_chunk = normalize_unicode_to_latex_tokens(a.text.trim());
        let dy_base = a.y_pt - baseline_y;
        let threshold = (max_fs * 0.24).max(2.0);
        if dy_base > threshold && a.font_size_pt <= max_fs * 0.85 {
            if let Some(prev) = tokens.last_mut() {
                prev.push_str(&format!("^{{{tex_chunk}}}"));
                continue;
            }
        } else if dy_base < -threshold && a.font_size_pt <= max_fs * 0.85 {
            if let Some(prev) = tokens.last_mut() {
                prev.push_str(&format!("_{{{tex_chunk}}}"));
                continue;
            }
        }
        tokens.push(tex_chunk);
    }

    tokens.join(" ")
}

/// Extracts candidate formulas from text spans on a page. If `explicit_region` is true,
/// the selected spans are always emitted as one formula ready for editing.
pub fn extract_formulas_from_spans(
    page_index: usize,
    spans: &[FormulaSpan],
    region_filter: Option<[f64; 4]>,
    explicit_region: bool,
) -> Vec<ExtractedFormula> {
    let filtered: Vec<FormulaSpan> = spans
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .filter(|s| region_filter.map_or(true, |r| spans_intersect_region(s, r)))
        .cloned()
        .collect();
    if filtered.is_empty() {
        return Vec::new();
    }

    if explicit_region {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut raw_parts = Vec::new();
        for s in &filtered {
            min_x = min_x.min(s.x_pt);
            max_x = max_x.max(s.x_pt + s.width_pt.max(2.0));
            min_y = min_y.min(s.y_pt);
            max_y = max_y.max(s.y_pt + s.height_pt.max(2.0));
            raw_parts.push(s.text.trim());
        }
        let region_pt =
            region_filter.unwrap_or([min_x, min_y, (max_x - min_x).max(1.0), (max_y - min_y).max(1.0)]);
        return vec![ExtractedFormula {
            id: 1,
            title: format!("Formula (Page {})", page_index + 1),
            page_index,
            region_pt,
            latex: reconstruct_latex_from_spans(&filtered),
            raw_text: raw_parts.join(" "),
        }];
    }

    // Group spans by horizontal proximity + vertical bands and emit lines containing math expressions.
    let mut sorted = filtered;
    sorted.sort_by(|a, b| {
        b.y_pt
            .partial_cmp(&a.y_pt)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x_pt.partial_cmp(&b.x_pt).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut groups: Vec<Vec<FormulaSpan>> = Vec::new();
    for sp in sorted {
        if let Some(g) = groups.last_mut() {
            let gy = g.iter().map(|s| s.y_pt).sum::<f64>() / g.len() as f64;
            if (gy - sp.y_pt).abs() <= 14.0 {
                g.push(sp);
                continue;
            }
        }
        groups.push(vec![sp]);
    }

    let mut out = Vec::new();
    let mut id = 1u64;
    for g in groups {
        let joined: String = g.iter().map(|s| s.text.trim()).collect::<Vec<_>>().join(" ");
        if !looks_like_math_text(&joined) {
            continue;
        }
        let min_x = g.iter().map(|s| s.x_pt).fold(f64::INFINITY, f64::min);
        let max_x = g
            .iter()
            .map(|s| s.x_pt + s.width_pt.max(2.0))
            .fold(f64::NEG_INFINITY, f64::max);
        let min_y = g.iter().map(|s| s.y_pt).fold(f64::INFINITY, f64::min);
        let max_y = g
            .iter()
            .map(|s| s.y_pt + s.height_pt.max(2.0))
            .fold(f64::NEG_INFINITY, f64::max);
        out.push(ExtractedFormula {
            id,
            title: format!("Formula {} (P{})", id, page_index + 1),
            page_index,
            region_pt: [min_x, min_y, (max_x - min_x).max(1.0), (max_y - min_y).max(1.0)],
            latex: reconstruct_latex_from_spans(&g),
            raw_text: joined,
        });
        id += 1;
    }
    out
}

fn read_braced_arg(s: &str) -> Option<(String, &str)> {
    let trimmed = s.trim_start();
    if let Some(after_open) = trimmed.strip_prefix('{') {
        let mut depth = 1usize;
        for (idx, ch) in after_open.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((after_open[..idx].to_string(), &after_open[idx + 1..]));
                    }
                }
                _ => {}
            }
        }
        Some((after_open.to_string(), ""))
    } else {
        let mut chars = trimmed.chars();
        let first = chars.next()?;
        Some((first.to_string(), chars.as_str()))
    }
}

fn replace_command_two_args(input: &str, cmd: &str, render: &dyn Fn(&str, &str) -> String) -> String {
    let mut cur = input.to_string();
    for _ in 0..32 {
        let Some(pos) = cur.find(cmd) else {
            break;
        };
        let after_cmd = &cur[pos + cmd.len()..];
        let Some((arg1, rest1)) = read_braced_arg(after_cmd) else {
            break;
        };
        let Some((arg2, rest2)) = read_braced_arg(rest1) else {
            break;
        };
        let r1 = replace_command_two_args(&arg1, cmd, render);
        let r2 = replace_command_two_args(&arg2, cmd, render);
        let rep = render(&r1, &r2);
        cur = format!("{}{}{}", &cur[..pos], rep, rest2);
    }
    cur
}

fn replace_command_one_arg(input: &str, cmd: &str, render: &dyn Fn(&str) -> String) -> String {
    let mut cur = input.to_string();
    for _ in 0..32 {
        let Some(pos) = cur.find(cmd) else {
            break;
        };
        let after_cmd = &cur[pos + cmd.len()..];
        let Some((arg1, rest)) = read_braced_arg(after_cmd) else {
            break;
        };
        let r1 = replace_command_one_arg(&arg1, cmd, render);
        let rep = render(&r1);
        cur = format!("{}{}{}", &cur[..pos], rep, rest);
    }
    cur
}

fn map_sup_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '+' => '⁺',
        '-' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'n' => 'ⁿ',
        'i' => 'ⁱ',
        'x' => 'ˣ',
        'y' => 'ʸ',
        _ => return None,
    })
}

fn map_sub_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        '+' => '₊',
        '-' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        'a' => 'ₐ',
        'e' => 'ₑ',
        'i' => 'ᵢ',
        'j' => 'ⱼ',
        'k' => 'ₖ',
        'n' => 'ₙ',
        'x' => 'ₓ',
        _ => return None,
    })
}

fn replace_latex_symbols_unicode(s: &str) -> String {
    let mut out = s.to_string();
    for (k, v) in [
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\epsilon", "ε"),
        ("\\theta", "θ"),
        ("\\lambda", "λ"),
        ("\\mu", "μ"),
        ("\\pi", "π"),
        ("\\rho", "ρ"),
        ("\\sigma", "σ"),
        ("\\tau", "τ"),
        ("\\phi", "φ"),
        ("\\omega", "ω"),
        ("\\Delta", "Δ"),
        ("\\Theta", "Θ"),
        ("\\Lambda", "Λ"),
        ("\\Pi", "Π"),
        ("\\Sigma", "Σ"),
        ("\\Phi", "Φ"),
        ("\\Omega", "Ω"),
        ("\\sum", "∑"),
        ("\\prod", "∏"),
        ("\\int", "∫"),
        ("\\infty", "∞"),
        ("\\partial", "∂"),
        ("\\nabla", "∇"),
        ("\\pm", "±"),
        ("\\times", "×"),
        ("\\cdot", "·"),
        ("\\div", "÷"),
        ("\\leq", "≤"),
        ("\\geq", "≥"),
        ("\\le", "≤"),
        ("\\ge", "≥"),
        ("\\neq", "≠"),
        ("\\approx", "≈"),
        ("\\to", "→"),
        ("\\in", "∈"),
    ] {
        out = out.replace(k, v);
    }
    out
}

pub fn latex_to_unicode(latex: &str) -> String {
    let mut s = replace_command_two_args(latex, "\\frac", &|a, b| format!("({a})/({b})"));
    s = replace_command_one_arg(&s, "\\sqrt", &|a| format!("√({a})"));
    s = replace_latex_symbols_unicode(&s);

    // Convert ^{...} and _{...}
    let mut out = String::new();
    let mut rest = s.as_str();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('^') {
            if let Some((arg, r)) = read_braced_arg(after) {
                if arg.chars().all(|c| map_sup_char(c).is_some()) {
                    for c in arg.chars() {
                        out.push(map_sup_char(c).unwrap());
                    }
                } else {
                    out.push('^');
                    out.push_str(&arg);
                }
                rest = r;
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('_') {
            if let Some((arg, r)) = read_braced_arg(after) {
                if arg.chars().all(|c| map_sub_char(c).is_some()) {
                    for c in arg.chars() {
                        out.push(map_sub_char(c).unwrap());
                    }
                } else {
                    out.push('_');
                    out.push_str(&arg);
                }
                rest = r;
                continue;
            }
        }
        let mut chs = rest.chars();
        if let Some(c) = chs.next() {
            if c != '{' && c != '}' {
                out.push(c);
            }
            rest = chs.as_str();
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn latex_to_asciimath(latex: &str) -> String {
    let mut s = replace_command_two_args(latex, "\\frac", &|a, b| format!("({a})/({b})"));
    s = replace_command_one_arg(&s, "\\sqrt", &|a| format!("sqrt({a})"));
    for (k, v) in [
        ("\\alpha", "alpha"),
        ("\\beta", "beta"),
        ("\\gamma", "gamma"),
        ("\\delta", "delta"),
        ("\\theta", "theta"),
        ("\\lambda", "lambda"),
        ("\\mu", "mu"),
        ("\\pi", "pi"),
        ("\\sigma", "sigma"),
        ("\\phi", "phi"),
        ("\\omega", "omega"),
        ("\\Delta", "Delta"),
        ("\\Sigma", "Sigma"),
        ("\\Omega", "Omega"),
        ("\\sum", "sum"),
        ("\\prod", "prod"),
        ("\\int", "int"),
        ("\\infty", "oo"),
        ("\\pm", "+-"),
        ("\\times", "xx"),
        ("\\div", "-:"),
        ("\\le", "<="),
        ("\\ge", ">="),
        ("\\neq", "!="),
        ("\\approx", "~~"),
        ("\\to", "->"),
    ] {
        s = s.replace(k, v);
    }
    s.replace('{', "(").replace('}', ")")
}

pub fn latex_to_typst(latex: &str) -> String {
    let mut s = replace_command_two_args(latex, "\\frac", &|a, b| format!("({a})/({b})"));
    s = replace_command_one_arg(&s, "\\sqrt", &|a| format!("sqrt({a})"));
    let s = s
        .replace("\\times", "times")
        .replace("\\cdot", "dot.op")
        .replace("\\pm", "plus.minus")
        .replace("\\le", "<=")
        .replace("\\ge", ">=")
        .replace("\\neq", "!=")
        .replace("\\infty", "infinity")
        .replace('\\', "");
    format!("$ {s} $")
}

pub fn latex_to_plain(latex: &str) -> String {
    let mut s = replace_command_two_args(latex, "\\frac", &|a, b| format!("({a})/({b})"));
    s = replace_command_one_arg(&s, "\\sqrt", &|a| format!("sqrt({a})"));
    s = s
        .replace("\\times", "*")
        .replace("\\cdot", "*")
        .replace("\\div", "/")
        .replace("\\pm", "+/-")
        .replace("\\le", "<=")
        .replace("\\ge", ">=")
        .replace("\\neq", "!=")
        .replace("\\approx", "~=")
        .replace('{', "(")
        .replace('}', ")");
    s.replace('\\', "")
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn expr_to_mathml_inner(s: &str) -> String {
    let mut cur = replace_command_two_args(s, "\\frac", &|a, b| {
        format!(
            "<mfrac><mrow>{}</mrow><mrow>{}</mrow></mfrac>",
            expr_to_mathml_inner(a),
            expr_to_mathml_inner(b)
        )
    });
    cur = replace_command_one_arg(&cur, "\\sqrt", &|a| {
        format!("<msqrt><mrow>{}</mrow></msqrt>", expr_to_mathml_inner(a))
    });
    let uni = replace_latex_symbols_unicode(&cur);
    let mut out = String::new();
    let chars: Vec<char> = uni.chars().collect();
    let mut idx = 0usize;
    while idx < chars.len() {
        let ch = chars[idx];
        if ch == '<' {
            // Keep already-built MathML tags intact
            if let Some(end_rel) = uni[uni.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(0)..].find("</mfrac>")
                .or_else(|| uni[uni.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(0)..].find("</msqrt>"))
            {
                let byte_start = uni.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(0);
                let tag_close = if uni[byte_start + end_rel..].starts_with("</mfrac>") { 8 } else { 8 };
                out.push_str(&uni[byte_start..byte_start + end_rel + tag_close]);
                idx = uni[..byte_start + end_rel + tag_close].chars().count();
                continue;
            }
        }
        if ch.is_whitespace() {
            idx += 1;
            continue;
        }
        if ch == '^' || ch == '_' {
            idx += 1;
            continue;
        }
        let atom = if ch.is_ascii_digit() {
            let mut num = String::new();
            while idx < chars.len() && (chars[idx].is_ascii_digit() || chars[idx] == '.') {
                num.push(chars[idx]);
                idx += 1;
            }
            format!("<mn>{num}</mn>")
        } else if ch.is_alphabetic() {
            idx += 1;
            format!("<mi>{}</mi>", xml_esc(&ch.to_string()))
        } else if ch == '{' || ch == '}' {
            idx += 1;
            String::new()
        } else {
            idx += 1;
            format!("<mo>{}</mo>", xml_esc(&ch.to_string()))
        };
        if !atom.is_empty() {
            // Check following ^ or _
            if idx < chars.len() && (chars[idx] == '^' || chars[idx] == '_') {
                let is_sup = chars[idx] == '^';
                let byte_after = uni.char_indices().nth(idx + 1).map(|(b, _)| b).unwrap_or(uni.len());
                if let Some((arg, rest)) = read_braced_arg(&uni[byte_after..]) {
                    let sub_xml = expr_to_mathml_inner(&arg);
                    let tag = if is_sup { "msup" } else { "msub" };
                    out.push_str(&format!("<{tag}>{atom}<mrow>{sub_xml}</mrow></{tag}>"));
                    idx = uni.chars().count() - rest.chars().count();
                    continue;
                }
            }
            out.push_str(&atom);
        }
    }
    out
}

pub fn latex_to_mathml(latex: &str) -> String {
    format!(
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\">\n  <mrow>{}</mrow>\n</math>",
        expr_to_mathml_inner(latex)
    )
}

pub fn latex_to_svg(latex: &str, font_size_px: f32, fg_hex: &str) -> String {
    let unicode = latex_to_unicode(latex);
    let fs = font_size_px.clamp(12.0, 72.0);
    let est_w = ((unicode.chars().count().max(4) as f32) * fs * 0.65 + 24.0).ceil();
    let est_h = (fs * 2.2 + 16.0).ceil();
    let baseline_y = est_h * 0.66;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{est_w}\" height=\"{est_h}\" viewBox=\"0 0 {est_w} {est_h}\">\n  \
        <text x=\"12\" y=\"{baseline_y:.1}\" font-family=\"Cambria Math, Times New Roman, serif\" font-size=\"{fs:.1}\" fill=\"{fg_hex}\">{}</text>\n\
        </svg>",
        xml_esc(&unicode)
    )
}

pub fn format_formula(latex: &str, fmt: FormulaFormat) -> String {
    match fmt {
        FormulaFormat::Latex => latex.to_string(),
        FormulaFormat::MathMl => latex_to_mathml(latex),
        FormulaFormat::Unicode => latex_to_unicode(latex),
        FormulaFormat::AsciiMath => latex_to_asciimath(latex),
        FormulaFormat::Typst => latex_to_typst(latex),
        FormulaFormat::PlainText => latex_to_plain(latex),
        FormulaFormat::Svg => latex_to_svg(latex, 24.0, "#111827"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstructs_fraction_superscript_and_formats_all_7_outputs() {
        let spans = vec![
            FormulaSpan { text: "E".into(), x_pt: 50.0, y_pt: 500.0, width_pt: 10.0, height_pt: 12.0, font_size_pt: 12.0 },
            FormulaSpan { text: "=".into(), x_pt: 64.0, y_pt: 500.0, width_pt: 9.0, height_pt: 12.0, font_size_pt: 12.0 },
            FormulaSpan { text: "m c".into(), x_pt: 78.0, y_pt: 500.0, width_pt: 22.0, height_pt: 12.0, font_size_pt: 12.0 },
            FormulaSpan { text: "2".into(), x_pt: 101.0, y_pt: 505.0, width_pt: 6.0, height_pt: 8.0, font_size_pt: 8.0 },
            FormulaSpan { text: "+".into(), x_pt: 112.0, y_pt: 500.0, width_pt: 9.0, height_pt: 12.0, font_size_pt: 12.0 },
            FormulaSpan { text: "a".into(), x_pt: 126.0, y_pt: 508.0, width_pt: 8.0, height_pt: 10.0, font_size_pt: 10.0 },
            FormulaSpan { text: "b".into(), x_pt: 126.0, y_pt: 493.0, width_pt: 8.0, height_pt: 10.0, font_size_pt: 10.0 },
        ];
        let found = extract_formulas_from_spans(0, &spans, None, true);
        assert_eq!(found.len(), 1);
        let tex = &found[0].latex;
        assert!(tex.contains("^{2}"), "got {tex}");
        assert!(tex.contains("\\frac{a}{b}"), "got {tex}");

        assert!(latex_to_unicode(tex).contains('²'));
        assert!(latex_to_mathml(tex).contains("<mfrac>"));
        assert!(latex_to_asciimath(tex).contains("(a)/(b)"));
        assert!(latex_to_typst(tex).starts_with("$ "));
        assert!(latex_to_plain(tex).contains("(a)/(b)"));
        assert!(latex_to_svg(tex, 20.0, "#000000").contains("<svg"));
    }
}
