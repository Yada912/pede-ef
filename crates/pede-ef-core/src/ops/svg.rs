//! Lightweight dependency-free SVG -> PDF vector importer.
//!
//! Supports `svg`/`g` nesting, `rect` (rounded), `circle`, `ellipse`, `line`, `polyline`, `polygon`,
//! `path` (all commands including arcs), transforms, fill/stroke colors (hex, rgb(), named),
//! opacity, stroke width/cap/join/dash, even-odd fill rule, simple `<style>` class rules and the
//! first stop color of gradients (flattened to a solid fill). Output is native PDF path operators.

use crate::error::{CoreError, Result};
use crate::ops::{append_page_operations, ensure_resource_subdict, page_id_at, page_media_box};
use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object};
use std::collections::HashMap;

type Matrix = [f64; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mat_mul(a: Matrix, b: Matrix) -> Matrix {
    // result = a * b (apply b first, then a) in SVG/PDF row-vector convention: [a b c d e f]
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgb(f64, f64, f64);

#[derive(Debug, Clone)]
struct Style {
    fill: Option<Rgb>,
    stroke: Option<Rgb>,
    stroke_width: f64,
    opacity: f64,
    fill_opacity: f64,
    stroke_opacity: f64,
    evenodd: bool,
    cap: i64,
    join: i64,
    dash: Vec<f64>,
    transform: Matrix,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fill: Some(Rgb(0.0, 0.0, 0.0)),
            stroke: None,
            stroke_width: 1.0,
            opacity: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            evenodd: false,
            cap: 0,
            join: 0,
            dash: Vec::new(),
            transform: IDENTITY,
        }
    }
}

#[derive(Debug, Clone)]
struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    closing: bool,
    self_closing: bool,
}

impl Tag {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

fn parse_tags(src: &str) -> Vec<Tag> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if src[i..].starts_with("<!--") {
            i = src[i..].find("-->").map(|p| i + p + 3).unwrap_or(b.len());
            continue;
        }
        if src[i..].starts_with("<![CDATA[") {
            i = src[i..].find("]]>").map(|p| i + p + 3).unwrap_or(b.len());
            continue;
        }
        if src[i..].starts_with("<?") {
            i = src[i..].find("?>").map(|p| i + p + 2).unwrap_or(b.len());
            continue;
        }
        if src[i..].starts_with("<!") {
            // DOCTYPE (may contain an internal subset in [...])
            let rest = &src[i..];
            let end = if let Some(open) = rest.find('[') {
                let gt = rest.find('>').unwrap_or(rest.len());
                if open < gt {
                    rest.find("]>").map(|p| p + 2).unwrap_or(rest.len())
                } else {
                    gt + 1
                }
            } else {
                rest.find('>').map(|p| p + 1).unwrap_or(rest.len())
            };
            i += end;
            continue;
        }
        // Real tag: find matching '>' respecting quotes
        let mut j = i + 1;
        let mut quote: u8 = 0;
        while j < b.len() {
            let c = b[j];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                break;
            }
            j += 1;
        }
        if j >= b.len() {
            break;
        }
        let inner = &src[i + 1..j];
        i = j + 1;
        let closing = inner.starts_with('/');
        let self_closing = inner.trim_end().ends_with('/');
        let body = inner.trim_start_matches('/').trim_end_matches('/').trim();
        let name_end = body
            .find(|c: char| c.is_whitespace())
            .unwrap_or(body.len());
        let name = body[..name_end].to_ascii_lowercase();
        let name = name.rsplit(':').next().unwrap_or(&name).to_string();
        let mut attrs = Vec::new();
        let mut rest = body[name_end..].trim_start();
        while !rest.is_empty() {
            let Some(eq) = rest.find('=') else { break };
            let key = rest[..eq].trim().to_string();
            let after = rest[eq + 1..].trim_start();
            let Some(q) = after.chars().next() else { break };
            if q != '"' && q != '\'' {
                break;
            }
            let Some(end) = after[1..].find(q) else { break };
            let value = after[1..1 + end].to_string();
            attrs.push((key, value));
            rest = after[end + 2..].trim_start();
        }
        out.push(Tag {
            name,
            attrs,
            closing,
            self_closing,
        });
    }
    out
}

fn named_color(name: &str) -> Option<Rgb> {
    let c = |r: u8, g: u8, b: u8| Some(Rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0));
    match name {
        "black" => c(0, 0, 0),
        "white" => c(255, 255, 255),
        "red" => c(255, 0, 0),
        "green" => c(0, 128, 0),
        "lime" => c(0, 255, 0),
        "blue" => c(0, 0, 255),
        "yellow" => c(255, 255, 0),
        "cyan" | "aqua" => c(0, 255, 255),
        "magenta" | "fuchsia" => c(255, 0, 255),
        "gray" | "grey" => c(128, 128, 128),
        "silver" => c(192, 192, 192),
        "maroon" => c(128, 0, 0),
        "olive" => c(128, 128, 0),
        "navy" => c(0, 0, 128),
        "purple" => c(128, 0, 128),
        "teal" => c(0, 128, 128),
        "orange" => c(255, 165, 0),
        "pink" => c(255, 192, 203),
        "brown" => c(165, 42, 42),
        "gold" => c(255, 215, 0),
        "lightgray" | "lightgrey" => c(211, 211, 211),
        "darkgray" | "darkgrey" => c(169, 169, 169),
        "darkblue" => c(0, 0, 139),
        "lightblue" => c(173, 216, 230),
        "darkgreen" => c(0, 100, 0),
        "crimson" => c(220, 20, 60),
        "indigo" => c(75, 0, 130),
        "violet" => c(238, 130, 238),
        "coral" => c(255, 127, 80),
        "salmon" => c(250, 128, 114),
        "tomato" => c(255, 99, 71),
        "skyblue" => c(135, 206, 235),
        "steelblue" => c(70, 130, 180),
        "slategray" | "slategrey" => c(112, 128, 144),
        "turquoise" => c(64, 224, 208),
        "khaki" => c(240, 230, 140),
        "beige" => c(245, 245, 220),
        "ivory" => c(255, 255, 240),
        "transparent" => None,
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Paint {
    None,
    Color(Rgb),
    Unknown,
}

fn parse_paint(val: &str, grads: &HashMap<String, Rgb>, current: Option<Rgb>) -> Paint {
    let v = val.trim();
    let lower = v.to_ascii_lowercase();
    if lower == "none" || lower == "transparent" {
        return Paint::None;
    }
    if lower == "currentcolor" {
        return current.map(Paint::Color).unwrap_or(Paint::Color(Rgb(0.0, 0.0, 0.0)));
    }
    if let Some(hex) = lower.strip_prefix('#') {
        let h: Vec<u8> = hex.bytes().collect();
        let p = |s: &[u8]| u8::from_str_radix(std::str::from_utf8(s).unwrap_or("0"), 16).unwrap_or(0);
        return match h.len() {
            3 => {
                let r = p(&[h[0], h[0]]);
                let g = p(&[h[1], h[1]]);
                let b = p(&[h[2], h[2]]);
                Paint::Color(Rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0))
            }
            6 | 8 => {
                let r = p(&h[0..2]);
                let g = p(&h[2..4]);
                let b = p(&h[4..6]);
                Paint::Color(Rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0))
            }
            _ => Paint::Unknown,
        };
    }
    if lower.starts_with("rgb") {
        if let (Some(a), Some(b)) = (lower.find('('), lower.find(')')) {
            let parts: Vec<f64> = lower[a + 1..b]
                .split([',', ' ', '/'])
                .filter(|s| !s.is_empty())
                .filter_map(|s| {
                    if let Some(p) = s.strip_suffix('%') {
                        p.parse::<f64>().ok().map(|v| v * 2.55)
                    } else {
                        s.parse::<f64>().ok()
                    }
                })
                .collect();
            if parts.len() >= 3 {
                return Paint::Color(Rgb(
                    (parts[0] / 255.0).clamp(0.0, 1.0),
                    (parts[1] / 255.0).clamp(0.0, 1.0),
                    (parts[2] / 255.0).clamp(0.0, 1.0),
                ));
            }
        }
        return Paint::Unknown;
    }
    if let Some(rest) = lower.strip_prefix("url(") {
        let id = rest
            .trim_start_matches(['#', '\'', '"', ' '])
            .split([')', '\'', '"'])
            .next()
            .unwrap_or("")
            .trim_start_matches('#')
            .to_string();
        return grads
            .get(&id)
            .copied()
            .map(Paint::Color)
            .unwrap_or(Paint::Color(Rgb(0.5, 0.5, 0.5)));
    }
    named_color(&lower).map(Paint::Color).unwrap_or(Paint::Unknown)
}

fn parse_len(v: &str) -> Option<f64> {
    let t = v.trim();
    let end = t
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(t.len());
    let (num, unit) = t.split_at(end);
    let n: f64 = num.parse().ok()?;
    let f = match unit.trim() {
        "" | "px" => 1.0,
        "pt" => 96.0 / 72.0,
        "mm" => 96.0 / 25.4,
        "cm" => 96.0 / 2.54,
        "in" => 96.0,
        "pc" => 16.0,
        "%" => return Some(n),
        _ => 1.0,
    };
    Some(n * f)
}

fn parse_numbers(s: &str) -> Vec<f64> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse::<f64>().ok())
        .collect()
}

fn parse_transform(s: &str) -> Matrix {
    let mut m = IDENTITY;
    let mut rest = s.trim();
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let Some(close) = rest[open..].find(')') else { break };
        let args = parse_numbers(&rest[open + 1..open + close]);
        let t: Matrix = match (name, args.as_slice()) {
            ("matrix", [a, b, c, d, e, f]) => [*a, *b, *c, *d, *e, *f],
            ("translate", [x]) => [1.0, 0.0, 0.0, 1.0, *x, 0.0],
            ("translate", [x, y, ..]) => [1.0, 0.0, 0.0, 1.0, *x, *y],
            ("scale", [s]) => [*s, 0.0, 0.0, *s, 0.0, 0.0],
            ("scale", [sx, sy, ..]) => [*sx, 0.0, 0.0, *sy, 0.0, 0.0],
            ("rotate", [a]) => {
                let r = a.to_radians();
                [r.cos(), r.sin(), -r.sin(), r.cos(), 0.0, 0.0]
            }
            ("rotate", [a, cx, cy, ..]) => {
                let r = a.to_radians();
                let rot = [r.cos(), r.sin(), -r.sin(), r.cos(), 0.0, 0.0];
                let to = [1.0, 0.0, 0.0, 1.0, *cx, *cy];
                let back = [1.0, 0.0, 0.0, 1.0, -*cx, -*cy];
                mat_mul(mat_mul(to, rot), back)
            }
            ("skewX", [a]) => [1.0, 0.0, a.to_radians().tan(), 1.0, 0.0, 0.0],
            ("skewY", [a]) => [1.0, a.to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => IDENTITY,
        };
        m = mat_mul(m, t);
        rest = &rest[open + close + 1..];
    }
    m
}

#[derive(Debug, Clone, Copy)]
enum Seg {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

const KAPPA: f64 = 0.552_284_749_830_793_4;

fn ellipse_segs(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<Seg> {
    let (ox, oy) = (rx * KAPPA, ry * KAPPA);
    vec![
        Seg::M(cx + rx, cy),
        Seg::C(cx + rx, cy + oy, cx + ox, cy + ry, cx, cy + ry),
        Seg::C(cx - ox, cy + ry, cx - rx, cy + oy, cx - rx, cy),
        Seg::C(cx - rx, cy - oy, cx - ox, cy - ry, cx, cy - ry),
        Seg::C(cx + ox, cy - ry, cx + rx, cy - oy, cx + rx, cy),
        Seg::Z,
    ]
}

fn rect_segs(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> Vec<Seg> {
    let rx = rx.clamp(0.0, w / 2.0);
    let ry = ry.clamp(0.0, h / 2.0);
    if rx <= 0.0 || ry <= 0.0 {
        return vec![
            Seg::M(x, y),
            Seg::L(x + w, y),
            Seg::L(x + w, y + h),
            Seg::L(x, y + h),
            Seg::Z,
        ];
    }
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    vec![
        Seg::M(x + rx, y),
        Seg::L(x + w - rx, y),
        Seg::C(x + w - rx + kx, y, x + w, y + ry - ky, x + w, y + ry),
        Seg::L(x + w, y + h - ry),
        Seg::C(x + w, y + h - ry + ky, x + w - rx + kx, y + h, x + w - rx, y + h),
        Seg::L(x + rx, y + h),
        Seg::C(x + rx - kx, y + h, x, y + h - ry + ky, x, y + h - ry),
        Seg::L(x, y + ry),
        Seg::C(x, y + ry - ky, x + rx - kx, y, x + rx, y),
        Seg::Z,
    ]
}

fn arc_to_beziers(
    x1: f64,
    y1: f64,
    mut rx: f64,
    mut ry: f64,
    phi_deg: f64,
    large: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
    out: &mut Vec<Seg>,
) {
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-9 || ry < 1e-9 {
        out.push(Seg::L(x2, y2));
        return;
    }
    let phi = phi_deg.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let dx = (x1 - x2) / 2.0;
    let dy = (y1 - y2) / 2.0;
    let x1p = cp * dx + sp * dy;
    let y1p = -sp * dx + cp * dy;
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut coef = if den.abs() < 1e-12 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large == sweep {
        coef = -coef;
    }
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-(ry * x1p) / rx);
    let cx = cp * cxp - sp * cyp + (x1 + x2) / 2.0;
    let cy = sp * cxp + cp * cyp + (y1 + y2) / 2.0;
    let ang = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let dot = ux * vx + uy * vy;
        let len = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let mut a = (dot / len.max(1e-12)).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let theta1 = ang(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut dtheta = ang(
        (x1p - cxp) / rx,
        (y1p - cyp) / ry,
        (-x1p - cxp) / rx,
        (-y1p - cyp) / ry,
    );
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f64::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f64::consts::TAU;
    }
    let n = (dtheta.abs() / (std::f64::consts::FRAC_PI_2)).ceil().max(1.0) as usize;
    let delta = dtheta / n as f64;
    let t = 4.0 / 3.0 * (delta / 4.0).tan();
    let mut th = theta1;
    for _ in 0..n {
        let (c1, s1) = (th.cos(), th.sin());
        let (c2, s2) = ((th + delta).cos(), (th + delta).sin());
        let p = |ex: f64, ey: f64| {
            (
                cp * rx * ex - sp * ry * ey + cx,
                sp * rx * ex + cp * ry * ey + cy,
            )
        };
        let (ax, ay) = p(c1 - t * s1, s1 + t * c1);
        let (bx, by) = p(c2 + t * s2, s2 - t * c2);
        let (ex, ey) = p(c2, s2);
        out.push(Seg::C(ax, ay, bx, by, ex, ey));
        th += delta;
    }
}

struct PathScanner<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> PathScanner<'a> {
    fn skip_sep(&mut self) {
        while self.i < self.s.len() && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',') {
            self.i += 1;
        }
    }
    fn peek_cmd(&mut self) -> Option<u8> {
        self.skip_sep();
        self.s.get(self.i).copied().filter(|c| c.is_ascii_alphabetic())
    }
    fn has_number(&mut self) -> bool {
        self.skip_sep();
        self.s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_digit() || matches!(*c, b'-' | b'+' | b'.'))
    }
    fn number(&mut self) -> Option<f64> {
        self.skip_sep();
        let start = self.i;
        if self.i < self.s.len() && matches!(self.s[self.i], b'-' | b'+') {
            self.i += 1;
        }
        let mut seen_dot = false;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == b'.' && !seen_dot {
                seen_dot = true;
                self.i += 1;
            } else if (c == b'e' || c == b'E')
                && self.i + 1 < self.s.len()
                && (self.s[self.i + 1].is_ascii_digit() || matches!(self.s[self.i + 1], b'-' | b'+'))
            {
                self.i += 2;
            } else {
                break;
            }
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }
    fn flag(&mut self) -> Option<bool> {
        self.skip_sep();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        Some(c == b'1')
    }
}

fn parse_path(d: &str) -> Vec<Seg> {
    let mut sc = PathScanner { s: d.as_bytes(), i: 0 };
    let mut out = Vec::new();
    let (mut cx, mut cy) = (0.0, 0.0);
    let (mut sx, mut sy) = (0.0, 0.0);
    let mut last_c2: Option<(f64, f64)> = None;
    let mut last_q: Option<(f64, f64)> = None;
    let mut cmd = b'M';
    loop {
        if let Some(c) = sc.peek_cmd() {
            sc.i += 1;
            cmd = c;
            if cmd == b'z' || cmd == b'Z' {
                out.push(Seg::Z);
                cx = sx;
                cy = sy;
                last_c2 = None;
                last_q = None;
                continue;
            }
        } else if !sc.has_number() {
            break;
        } else if cmd == b'M' {
            cmd = b'L';
        } else if cmd == b'm' {
            cmd = b'l';
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (cx, cy) } else { (0.0, 0.0) };
        macro_rules! num {
            () => {
                match sc.number() {
                    Some(v) => v,
                    None => return out,
                }
            };
        }
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (x, y) = (num!() + ox, num!() + oy);
                out.push(Seg::M(x, y));
                cx = x;
                cy = y;
                sx = x;
                sy = y;
                last_c2 = None;
                last_q = None;
            }
            b'L' => {
                let (x, y) = (num!() + ox, num!() + oy);
                out.push(Seg::L(x, y));
                cx = x;
                cy = y;
                last_c2 = None;
                last_q = None;
            }
            b'H' => {
                let x = num!() + ox;
                out.push(Seg::L(x, cy));
                cx = x;
                last_c2 = None;
                last_q = None;
            }
            b'V' => {
                let y = num!() + oy;
                out.push(Seg::L(cx, y));
                cy = y;
                last_c2 = None;
                last_q = None;
            }
            b'C' => {
                let (x1, y1) = (num!() + ox, num!() + oy);
                let (x2, y2) = (num!() + ox, num!() + oy);
                let (x, y) = (num!() + ox, num!() + oy);
                out.push(Seg::C(x1, y1, x2, y2, x, y));
                cx = x;
                cy = y;
                last_c2 = Some((x2, y2));
                last_q = None;
            }
            b'S' => {
                let (x1, y1) = last_c2.map(|(px, py)| (2.0 * cx - px, 2.0 * cy - py)).unwrap_or((cx, cy));
                let (x2, y2) = (num!() + ox, num!() + oy);
                let (x, y) = (num!() + ox, num!() + oy);
                out.push(Seg::C(x1, y1, x2, y2, x, y));
                cx = x;
                cy = y;
                last_c2 = Some((x2, y2));
                last_q = None;
            }
            b'Q' => {
                let (qx, qy) = (num!() + ox, num!() + oy);
                let (x, y) = (num!() + ox, num!() + oy);
                out.push(Seg::C(
                    cx + 2.0 / 3.0 * (qx - cx),
                    cy + 2.0 / 3.0 * (qy - cy),
                    x + 2.0 / 3.0 * (qx - x),
                    y + 2.0 / 3.0 * (qy - y),
                    x,
                    y,
                ));
                cx = x;
                cy = y;
                last_q = Some((qx, qy));
                last_c2 = None;
            }
            b'T' => {
                let (qx, qy) = last_q.map(|(px, py)| (2.0 * cx - px, 2.0 * cy - py)).unwrap_or((cx, cy));
                let (x, y) = (num!() + ox, num!() + oy);
                out.push(Seg::C(
                    cx + 2.0 / 3.0 * (qx - cx),
                    cy + 2.0 / 3.0 * (qy - cy),
                    x + 2.0 / 3.0 * (qx - x),
                    y + 2.0 / 3.0 * (qy - y),
                    x,
                    y,
                ));
                cx = x;
                cy = y;
                last_q = Some((qx, qy));
                last_c2 = None;
            }
            b'A' => {
                let rx = num!();
                let ry = num!();
                let rot = num!();
                let Some(large) = sc.flag() else { return out };
                let Some(sweep) = sc.flag() else { return out };
                let (x, y) = (num!() + ox, num!() + oy);
                arc_to_beziers(cx, cy, rx, ry, rot, large, sweep, x, y, &mut out);
                cx = x;
                cy = y;
                last_c2 = None;
                last_q = None;
            }
            _ => break,
        }
    }
    out
}

fn extract_css_rules(src: &str) -> HashMap<String, String> {
    let mut rules = HashMap::new();
    let mut rest = src;
    while let Some(start) = rest.find("<style") {
        let after = &rest[start..];
        let Some(gt) = after.find('>') else { break };
        let Some(end) = after.find("</style>") else { break };
        if end > gt {
            let css = &after[gt + 1..end];
            let css = css.replace("<![CDATA[", "").replace("]]>", "");
            for block in css.split('}') {
                if let Some((sel, decl)) = block.split_once('{') {
                    for s in sel.split(',') {
                        let key = s.trim().to_string();
                        if !key.is_empty() {
                            rules
                                .entry(key)
                                .and_modify(|e: &mut String| {
                                    e.push(';');
                                    e.push_str(decl.trim());
                                })
                                .or_insert_with(|| decl.trim().to_string());
                        }
                    }
                }
            }
        }
        rest = &after[end + 8..];
    }
    rules
}

fn collect_gradients(tags: &[Tag]) -> HashMap<String, Rgb> {
    let mut map = HashMap::new();
    let mut current: Option<String> = None;
    let empty = HashMap::new();
    for t in tags {
        if t.name == "lineargradient" || t.name == "radialgradient" {
            current = if t.closing { None } else { t.attr("id").map(str::to_string) };
        } else if t.name == "stop" && !t.closing {
            if let Some(id) = &current {
                if map.contains_key(id) {
                    continue;
                }
                let mut color = t.attr("stop-color").map(str::to_string);
                if let Some(style) = t.attr("style") {
                    for decl in style.split(';') {
                        if let Some((k, v)) = decl.split_once(':') {
                            if k.trim() == "stop-color" {
                                color = Some(v.trim().to_string());
                            }
                        }
                    }
                }
                if let Some(Paint::Color(c)) = color.map(|c| parse_paint(&c, &empty, None)) {
                    map.insert(id.clone(), c);
                }
            }
        }
    }
    map
}

fn apply_decl(style: &mut Style, key: &str, value: &str, grads: &HashMap<String, Rgb>) {
    let v = value.trim();
    match key.trim() {
        "fill" => match parse_paint(v, grads, style.fill) {
            Paint::None => style.fill = None,
            Paint::Color(c) => style.fill = Some(c),
            Paint::Unknown => {}
        },
        "stroke" => match parse_paint(v, grads, style.stroke) {
            Paint::None => style.stroke = None,
            Paint::Color(c) => style.stroke = Some(c),
            Paint::Unknown => {}
        },
        "stroke-width" => {
            if let Some(w) = parse_len(v) {
                style.stroke_width = w;
            }
        }
        "opacity" => style.opacity *= v.parse::<f64>().unwrap_or(1.0).clamp(0.0, 1.0),
        "fill-opacity" => style.fill_opacity = v.parse::<f64>().unwrap_or(1.0).clamp(0.0, 1.0),
        "stroke-opacity" => style.stroke_opacity = v.parse::<f64>().unwrap_or(1.0).clamp(0.0, 1.0),
        "fill-rule" => style.evenodd = v == "evenodd",
        "stroke-linecap" => {
            style.cap = match v {
                "round" => 1,
                "square" => 2,
                _ => 0,
            }
        }
        "stroke-linejoin" => {
            style.join = match v {
                "round" => 1,
                "bevel" => 2,
                _ => 0,
            }
        }
        "stroke-dasharray" => {
            style.dash = if v == "none" { Vec::new() } else { parse_numbers(v) };
        }
        _ => {}
    }
}

fn style_for(tag: &Tag, parent: &Style, css: &HashMap<String, String>, grads: &HashMap<String, Rgb>) -> Style {
    let mut st = parent.clone();
    st.opacity = 1.0 * parent.opacity;
    let mut local_opacity_applied = false;
    let _ = &mut local_opacity_applied;
    if let Some(t) = tag.attr("transform") {
        st.transform = mat_mul(parent.transform, parse_transform(t));
    }
    // Presentation attributes
    for (k, v) in &tag.attrs {
        apply_decl(&mut st, k, v, grads);
    }
    // CSS by tag name, class, id
    let mut css_keys = vec![tag.name.clone()];
    if let Some(cls) = tag.attr("class") {
        for c in cls.split_whitespace() {
            css_keys.push(format!(".{c}"));
        }
    }
    if let Some(id) = tag.attr("id") {
        css_keys.push(format!("#{id}"));
    }
    for k in css_keys {
        if let Some(decls) = css.get(&k) {
            for d in decls.split(';') {
                if let Some((dk, dv)) = d.split_once(':') {
                    apply_decl(&mut st, dk, dv, grads);
                }
            }
        }
    }
    if let Some(s) = tag.attr("style") {
        for d in s.split(';') {
            if let Some((dk, dv)) = d.split_once(':') {
                apply_decl(&mut st, dk, dv, grads);
            }
        }
    }
    st
}

fn shape_segs(tag: &Tag) -> Option<Vec<Seg>> {
    let f = |k: &str| tag.attr(k).and_then(parse_len).unwrap_or(0.0);
    match tag.name.as_str() {
        "rect" => {
            let (w, h) = (f("width"), f("height"));
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let mut rx = tag.attr("rx").and_then(parse_len);
            let mut ry = tag.attr("ry").and_then(parse_len);
            if rx.is_none() {
                rx = ry;
            }
            if ry.is_none() {
                ry = rx;
            }
            Some(rect_segs(f("x"), f("y"), w, h, rx.unwrap_or(0.0), ry.unwrap_or(0.0)))
        }
        "circle" => {
            let r = f("r");
            (r > 0.0).then(|| ellipse_segs(f("cx"), f("cy"), r, r))
        }
        "ellipse" => {
            let (rx, ry) = (f("rx"), f("ry"));
            (rx > 0.0 && ry > 0.0).then(|| ellipse_segs(f("cx"), f("cy"), rx, ry))
        }
        "line" => Some(vec![Seg::M(f("x1"), f("y1")), Seg::L(f("x2"), f("y2"))]),
        "polyline" | "polygon" => {
            let nums = parse_numbers(tag.attr("points")?);
            if nums.len() < 4 {
                return None;
            }
            let mut v = vec![Seg::M(nums[0], nums[1])];
            for p in nums[2..].chunks_exact(2) {
                v.push(Seg::L(p[0], p[1]));
            }
            if tag.name == "polygon" {
                v.push(Seg::Z);
            }
            Some(v)
        }
        "path" => {
            let segs = parse_path(tag.attr("d")?);
            (!segs.is_empty()).then_some(segs)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SvgViewport {
    pub min_x: f64,
    pub min_y: f64,
    pub width: f64,
    pub height: f64,
}

/// Intrinsic size (in CSS px) and viewBox of the root `<svg>` element.
pub fn svg_viewport(svg: &str) -> Option<SvgViewport> {
    let tags = parse_tags(svg);
    let root = tags.iter().find(|t| t.name == "svg" && !t.closing)?;
    let vb = root.attr("viewBox").or_else(|| root.attr("viewbox")).map(parse_numbers);
    let w_attr = root.attr("width").filter(|v| !v.contains('%')).and_then(parse_len);
    let h_attr = root.attr("height").filter(|v| !v.contains('%')).and_then(parse_len);
    match vb.as_deref() {
        Some([x, y, w, h]) if *w > 0.0 && *h > 0.0 => Some(SvgViewport {
            min_x: *x,
            min_y: *y,
            width: *w,
            height: *h,
        }),
        _ => {
            let (w, h) = (w_attr?, h_attr?);
            (w > 0.0 && h > 0.0).then_some(SvgViewport {
                min_x: 0.0,
                min_y: 0.0,
                width: w,
                height: h,
            })
        }
    }
}

/// Intrinsic size of the SVG in PDF points (96 CSS px = 72 pt).
pub fn svg_intrinsic_size_pt(svg: &str) -> Option<(f64, f64)> {
    let root_tags = parse_tags(svg);
    let root = root_tags.iter().find(|t| t.name == "svg" && !t.closing)?;
    let vp = svg_viewport(svg)?;
    let w = root.attr("width").filter(|v| !v.contains('%')).and_then(parse_len).unwrap_or(vp.width);
    let h = root.attr("height").filter(|v| !v.contains('%')).and_then(parse_len).unwrap_or(vp.height);
    Some((w * 0.75, h * 0.75))
}

fn rf(v: f64) -> Object {
    Object::Real(v)
}

fn emit_segs(ops: &mut Vec<Operation>, segs: &[Seg]) {
    for s in segs {
        match *s {
            Seg::M(x, y) => ops.push(Operation::new("m", vec![rf(x), rf(y)])),
            Seg::L(x, y) => ops.push(Operation::new("l", vec![rf(x), rf(y)])),
            Seg::C(a, b, c, d, e, f) => ops.push(Operation::new("c", vec![rf(a), rf(b), rf(c), rf(d), rf(e), rf(f)])),
            Seg::Z => ops.push(Operation::new("h", vec![])),
        }
    }
}

/// Convert an SVG document to PDF content operations plus the opacity levels used.
/// `place` maps SVG user space (y-down) into PDF page space.
fn svg_to_ops(svg: &str, place: Matrix, gs_for: &mut dyn FnMut(f64, f64) -> String) -> Vec<Operation> {
    let tags = parse_tags(svg);
    let css = extract_css_rules(svg);
    let grads = collect_gradients(&tags);
    let mut ops: Vec<Operation> = Vec::new();
    let mut stack: Vec<Style> = vec![Style::default()];
    let mut hidden = 0usize;
    let mut seen_root = false;
    let vp = svg_viewport(svg);

    for tag in &tags {
        let hidden_tag = matches!(
            tag.name.as_str(),
            "defs" | "clippath" | "mask" | "symbol" | "pattern" | "lineargradient" | "radialgradient" | "style"
                | "title" | "desc" | "metadata" | "marker" | "filter" | "text" | "foreignobject"
        );
        if tag.closing {
            if hidden > 0 && hidden_tag {
                hidden -= 1;
            } else if hidden == 0 && (tag.name == "g" || tag.name == "svg" || tag.name == "a") && stack.len() > 1 {
                stack.pop();
            }
            continue;
        }
        if hidden_tag {
            if !tag.self_closing {
                hidden += 1;
            }
            continue;
        }
        if hidden > 0 {
            continue;
        }
        match tag.name.as_str() {
            "svg" => {
                let mut st = style_for(tag, stack.last().unwrap(), &css, &grads);
                if !seen_root {
                    seen_root = true;
                    // Root viewBox origin shift handled through the placement matrix.
                    st.transform = IDENTITY;
                    let _ = vp;
                } else {
                    st.transform = stack.last().unwrap().transform;
                }
                if !tag.self_closing {
                    stack.push(st);
                }
            }
            "g" | "a" => {
                let st = style_for(tag, stack.last().unwrap(), &css, &grads);
                if !tag.self_closing {
                    stack.push(st);
                }
            }
            "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path" => {
                let Some(segs) = shape_segs(tag) else { continue };
                let st = style_for(tag, stack.last().unwrap(), &css, &grads);
                let fill = st.fill.filter(|_| tag.name != "line");
                let stroke = st.stroke.filter(|_| st.stroke_width > 0.0);
                if fill.is_none() && stroke.is_none() {
                    continue;
                }
                ops.push(Operation::new("q", vec![]));
                let m = mat_mul(place, st.transform);
                ops.push(Operation::new(
                    "cm",
                    vec![rf(m[0]), rf(m[1]), rf(m[2]), rf(m[3]), rf(m[4]), rf(m[5])],
                ));
                let ca = st.opacity * st.fill_opacity;
                let cs = st.opacity * st.stroke_opacity;
                if ca < 0.999 || cs < 0.999 {
                    let gs = gs_for(ca, cs);
                    ops.push(Operation::new("gs", vec![Object::Name(gs.into_bytes())]));
                }
                if let Some(Rgb(r, g, b)) = fill {
                    ops.push(Operation::new("rg", vec![rf(r), rf(g), rf(b)]));
                }
                if let Some(Rgb(r, g, b)) = stroke {
                    ops.push(Operation::new("RG", vec![rf(r), rf(g), rf(b)]));
                    ops.push(Operation::new("w", vec![rf(st.stroke_width)]));
                    ops.push(Operation::new("J", vec![Object::Integer(st.cap)]));
                    ops.push(Operation::new("j", vec![Object::Integer(st.join)]));
                    if !st.dash.is_empty() {
                        ops.push(Operation::new(
                            "d",
                            vec![Object::Array(st.dash.iter().map(|d| rf(*d)).collect()), rf(0.0)],
                        ));
                    }
                }
                emit_segs(&mut ops, &segs);
                let paint = match (fill.is_some(), stroke.is_some(), st.evenodd) {
                    (true, true, false) => "B",
                    (true, true, true) => "B*",
                    (true, false, false) => "f",
                    (true, false, true) => "f*",
                    _ => "S",
                };
                ops.push(Operation::new(paint, vec![]));
                ops.push(Operation::new("Q", vec![]));
            }
            _ => {}
        }
    }
    ops
}

#[derive(Debug, Clone, Copy)]
pub struct SvgPlacement {
    /// Bottom-left X on the PDF page, in points.
    pub x_pt: f64,
    /// Bottom-left Y on the PDF page, in points.
    pub y_pt: f64,
    /// Target width in points (`None` = intrinsic / auto-fit).
    pub width_pt: Option<f64>,
    pub height_pt: Option<f64>,
}

/// Draw an SVG as native vector content on a PDF page. Returns the placed size `(w, h)` in points.
pub fn add_svg_to_page(doc: &mut Document, page_idx: usize, svg: &str, place: SvgPlacement) -> Result<(f64, f64)> {
    let vp = svg_viewport(svg).ok_or_else(|| CoreError::Operation("SVG has no usable size or viewBox".into()))?;
    let (iw, ih) = svg_intrinsic_size_pt(svg).unwrap_or((vp.width * 0.75, vp.height * 0.75));
    let page_id = page_id_at(doc, page_idx)?;
    let mb = page_media_box(doc, page_id);
    let (pw, ph) = ((mb[2] - mb[0]).abs(), (mb[3] - mb[1]).abs());

    let (w, h) = match (place.width_pt, place.height_pt) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * ih / iw.max(1e-6)),
        (None, Some(h)) => (h * iw / ih.max(1e-6), h),
        (None, None) => {
            let fit = (pw * 0.6 / iw.max(1e-6)).min(ph * 0.6 / ih.max(1e-6)).min(1.0);
            (iw * fit, ih * fit)
        }
    };
    let sx = w / vp.width;
    let sy = h / vp.height;
    // SVG (y-down) -> PDF (y-up): X = x0 + (u - minx)*sx ; Y = y0 + h - (v - miny)*sy
    let place_m: Matrix = [
        sx,
        0.0,
        0.0,
        -sy,
        place.x_pt - vp.min_x * sx,
        place.y_pt + h + vp.min_y * sy,
    ];

    let gs_dict_id = ensure_resource_subdict(doc, page_id, b"ExtGState")?;
    let mut pending_gs: Vec<(String, f64, f64)> = Vec::new();
    let mut counter = 0usize;
    let mut gs_for = |ca: f64, cs: f64| -> String {
        if let Some((name, _, _)) = pending_gs.iter().find(|(_, a, b)| (a - ca).abs() < 1e-4 && (b - cs).abs() < 1e-4) {
            return name.clone();
        }
        counter += 1;
        let name = format!("PedeSvgGS{}_{}", page_idx, counter + pending_gs.len() * 0);
        pending_gs.push((name.clone(), ca, cs));
        name
    };
    let ops = svg_to_ops(svg, place_m, &mut gs_for);
    if ops.is_empty() {
        return Err(CoreError::Operation(
            "SVG contained no drawable shapes (text, images and filters are not supported)".into(),
        ));
    }
    for (name, ca, cs) in pending_gs {
        let mut gs = Dictionary::new();
        gs.set("Type", Object::Name(b"ExtGState".to_vec()));
        gs.set("ca", Object::Real(ca));
        gs.set("CA", Object::Real(cs));
        let gs_id = doc.add_object(Object::Dictionary(gs));
        doc.get_dictionary_mut(gs_dict_id)?
            .set(name.into_bytes(), Object::Reference(gs_id));
    }

    let mut wrapped = Vec::with_capacity(ops.len() + 2);
    wrapped.push(Operation::new("q", vec![]));
    wrapped.extend(ops);
    wrapped.push(Operation::new("Q", vec![]));
    append_page_operations(doc, page_id, wrapped)?;
    Ok((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_svg_paths_and_colors() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50" width="200" height="100">
            <style>.b{fill:#00ff00}</style>
            <g transform="translate(5 5)" stroke="red" stroke-width="2">
              <rect x="0" y="0" width="20" height="10" rx="2" fill="blue"/>
              <path class="b" d="M10 10 h20 v20 H10 z M50 10 a10 10 0 1 1 -20 0 a10 10 0 1 1 20 0"/>
              <circle cx="80" cy="25" r="10" fill="url(#g)"/>
            </g>
            <linearGradient id="g"><stop offset="0" stop-color="#ff8800"/></linearGradient>
        </svg>"##;
        let vp = svg_viewport(svg).unwrap();
        assert_eq!((vp.width, vp.height), (100.0, 50.0));
        let (w, h) = svg_intrinsic_size_pt(svg).unwrap();
        assert!((w - 150.0).abs() < 1e-6 && (h - 75.0).abs() < 1e-6);
        let mut names = Vec::new();
        let ops = svg_to_ops(svg, IDENTITY, &mut |_, _| {
            names.push(());
            "G".into()
        });
        let kinds: Vec<&str> = ops.iter().map(|o| o.operator.as_str()).collect();
        assert_eq!(kinds.iter().filter(|k| **k == "q").count(), 3);
        assert!(kinds.contains(&"B"), "rect with fill+stroke should use B");
        assert!(kinds.contains(&"c"), "circle/arc/rounded rect produce curves");
        let green = ops.iter().any(|o| {
            o.operator == "rg"
                && matches!(o.operands.as_slice(), [Object::Real(r), Object::Real(g), Object::Real(b)]
                    if *r == 0.0 && *g == 1.0 && *b == 0.0)
        });
        assert!(green, "CSS class fill should resolve");
        let orange = ops.iter().any(|o| {
            o.operator == "rg"
                && matches!(o.operands.as_slice(), [Object::Real(r), Object::Real(g), _] if *r == 1.0 && (*g - 0.5333).abs() < 0.01)
        });
        assert!(orange, "gradient fill flattens to first stop color");
    }

    #[test]
    fn arc_segments_end_at_target() {
        let segs = parse_path("M0 0 A10 10 0 0 1 20 0");
        match segs.last().unwrap() {
            Seg::C(.., x, y) => assert!((x - 20.0).abs() < 1e-6 && y.abs() < 1e-6),
            other => panic!("unexpected {other:?}"),
        }
    }
}
