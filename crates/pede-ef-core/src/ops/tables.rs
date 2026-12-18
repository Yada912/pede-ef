//! Multi-page PDF spreadsheet / table detector, stitcher, and multi-format exporter
//! (CSV, TSV, Markdown, HTML, JSON, and pure-Rust OOXML `.xlsx`).
//!
//! Supports two complementary detection strategies:
//! 1. **Outline / Ruled-Grid Detection (`RuledOutline`)**: Parses vector cell borders and thin
//!    filled divider bars (`TableRuleSegment`) to recover exact cell grids, merged cells
//!    (`rowspan` / `colspan`), and booktabs-style horizontal-rule tables.
//! 2. **Layout / Alignment / Distance Fallback (`LayoutHeuristic`)**: Groups nearby word runs by
//!    typical spacing, discovers column gutters from whitespace valleys and left/right/center
//!    alignments across multi-cell rows, folds wrapped continuation lines, and infers colspan
//!    for spanning headers without borders.

use crate::ops::vectors::{PathSegment, PdfVectorObject};
use flate2::write::DeflateEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableCellSpan {
    pub page_index: usize,
    pub text: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TableRuleSegment {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableMergedCell {
    /// 0-based grid row index where `0` is the header row and `1..=rows.len()` are body rows.
    pub row: usize,
    pub col: usize,
    pub rowspan: usize,
    pub colspan: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TableDetectionMode {
    #[default]
    RuledOutline,
    LayoutHeuristic,
}

impl TableDetectionMode {
    pub fn label(self) -> &'static str {
        match self {
            TableDetectionMode::RuledOutline => "Outline Grid",
            TableDetectionMode::LayoutHeuristic => "Layout / Alignment",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedTable {
    pub id: u64,
    pub title: String,
    pub page_start: usize,
    pub page_end: usize,
    pub col_bounds_pt: Vec<[f64; 2]>,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub region_pt: Option<[f64; 4]>,
    pub merged_pages: Vec<usize>,
    #[serde(default)]
    pub merges: Vec<TableMergedCell>,
    #[serde(default)]
    pub detection_mode: TableDetectionMode,
}

impl ExtractedTable {
    pub fn col_count(&self) -> usize {
        self.headers
            .len()
            .max(self.rows.iter().map(|r| r.len()).max().unwrap_or(0))
            .max(1)
    }

    pub fn normalize_grid(&mut self) {
        let cols = self.col_count();
        let total_rows = 1 + self.rows.len();
        while self.headers.len() < cols {
            self.headers.push(format!("Col {}", self.headers.len() + 1));
        }
        for r in &mut self.rows {
            while r.len() < cols {
                r.push(String::new());
            }
        }
        self.merges.retain(|m| {
            m.row < total_rows && m.col < cols && (m.rowspan > 1 || m.colspan > 1)
        });
        for m in &mut self.merges {
            m.rowspan = m.rowspan.max(1).min(total_rows - m.row);
            m.colspan = m.colspan.max(1).min(cols - m.col);
        }
        self.merges.retain(|m| m.rowspan > 1 || m.colspan > 1);
    }
}

/// Extracts horizontal and vertical axis-aligned rule segments from PDF vector objects.
/// Recognizes stroked paths/boxes and thin filled divider bars while ignoring broad shaded fills.
pub fn extract_table_rules_from_vectors(vectors: &[PdfVectorObject]) -> Vec<TableRuleSegment> {
    let mut rules = Vec::new();
    for v in vectors {
        let bx = v.bbox_pt[0];
        let by = v.bbox_pt[1];
        let bw = v.bbox_pt[2].abs();
        let bh = v.bbox_pt[3].abs();

        // Thin filled horizontal/vertical divider bars (common in Word/LaTeX/HTML-to-PDF exports).
        if v.fill_rgb.is_some() {
            if bw <= 3.5 && bh >= 6.0 {
                let x = bx + bw * 0.5;
                rules.push(TableRuleSegment {
                    x0: x,
                    y0: by,
                    x1: x,
                    y1: by + bh,
                });
            }
            if bh <= 3.5 && bw >= 8.0 {
                let y = by + bh * 0.5;
                rules.push(TableRuleSegment {
                    x0: bx,
                    y0: y,
                    x1: bx + bw,
                    y1: y,
                });
            }
        }

        if v.stroke_rgb.is_some() {
            let mut cur = (0.0f64, 0.0f64);
            let mut sub_start = (0.0f64, 0.0f64);
            let mut push_edge = |p0: (f64, f64), p1: (f64, f64)| {
                let dx = (p1.0 - p0.0).abs();
                let dy = (p1.1 - p0.1).abs();
                if (dy <= 2.0 && dx >= 8.0) || (dx <= 2.0 && dy >= 6.0) {
                    rules.push(TableRuleSegment {
                        x0: p0.0,
                        y0: p0.1,
                        x1: p1.0,
                        y1: p1.1,
                    });
                }
            };
            for seg in &v.segments {
                match *seg {
                    PathSegment::MoveTo(x, y) => {
                        cur = (x, y);
                        sub_start = (x, y);
                    }
                    PathSegment::LineTo(x, y) => {
                        push_edge(cur, (x, y));
                        cur = (x, y);
                    }
                    PathSegment::CurveTo(_, _, _, _, x3, y3) => {
                        cur = (x3, y3);
                    }
                    PathSegment::Close => {
                        push_edge(cur, sub_start);
                        cur = sub_start;
                    }
                }
            }
        }
    }
    rules
}

fn spans_intersect_region(span: &TableCellSpan, r: [f64; 4]) -> bool {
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

fn filter_rule_segments(rules: &[TableRuleSegment], r: [f64; 4]) -> Vec<TableRuleSegment> {
    let min_x = r[0].min(r[0] + r[2]) - 4.0;
    let max_x = r[0].max(r[0] + r[2]) + 4.0;
    let min_y = r[1].min(r[1] + r[3]) - 4.0;
    let max_y = r[1].max(r[1] + r[3]) + 4.0;
    rules
        .iter()
        .copied()
        .filter(|s| {
            let sx0 = s.x0.min(s.x1);
            let sx1 = s.x0.max(s.x1);
            let sy0 = s.y0.min(s.y1);
            let sy1 = s.y0.max(s.y1);
            sx1 >= min_x && sx0 <= max_x && sy1 >= min_y && sy0 <= max_y
        })
        .collect()
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct HSeg {
    y: f64,
    x0: f64,
    x1: f64,
}

#[derive(Debug, Clone, Copy)]
struct VSeg {
    x: f64,
    y0: f64,
    y1: f64,
}

fn consolidate_hsegs(raw: &mut Vec<HSeg>) -> Vec<HSeg> {
    if raw.is_empty() {
        return Vec::new();
    }
    raw.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
    let mut clusters: Vec<Vec<HSeg>> = Vec::new();
    for seg in raw.drain(..) {
        if let Some(last) = clusters.last_mut() {
            let mean_y = last.iter().map(|s| s.y).sum::<f64>() / last.len() as f64;
            if (seg.y - mean_y).abs() <= 2.5 {
                last.push(seg);
                continue;
            }
        }
        clusters.push(vec![seg]);
    }
    let mut out = Vec::new();
    for mut cl in clusters {
        let mean_y = cl.iter().map(|s| s.y).sum::<f64>() / cl.len() as f64;
        cl.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
        let mut merged: Vec<HSeg> = Vec::new();
        for s in cl {
            if let Some(last) = merged.last_mut() {
                if s.x0 <= last.x1 + 3.0 {
                    last.x1 = last.x1.max(s.x1);
                    continue;
                }
            }
            merged.push(HSeg {
                y: mean_y,
                x0: s.x0,
                x1: s.x1,
            });
        }
        out.extend(merged);
    }
    out
}

fn consolidate_vsegs(raw: &mut Vec<VSeg>) -> Vec<VSeg> {
    if raw.is_empty() {
        return Vec::new();
    }
    raw.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    let mut clusters: Vec<Vec<VSeg>> = Vec::new();
    for seg in raw.drain(..) {
        if let Some(last) = clusters.last_mut() {
            let mean_x = last.iter().map(|s| s.x).sum::<f64>() / last.len() as f64;
            if (seg.x - mean_x).abs() <= 2.5 {
                last.push(seg);
                continue;
            }
        }
        clusters.push(vec![seg]);
    }
    let mut out = Vec::new();
    for mut cl in clusters {
        let mean_x = cl.iter().map(|s| s.x).sum::<f64>() / cl.len() as f64;
        cl.sort_by(|a, b| a.y0.partial_cmp(&b.y0).unwrap_or(std::cmp::Ordering::Equal));
        let mut merged: Vec<VSeg> = Vec::new();
        for s in cl {
            if let Some(last) = merged.last_mut() {
                if s.y0 <= last.y1 + 3.0 {
                    last.y1 = last.y1.max(s.y1);
                    continue;
                }
            }
            merged.push(VSeg {
                x: mean_x,
                y0: s.y0,
                y1: s.y1,
            });
        }
        out.extend(merged);
    }
    out
}

fn cluster_coords_asc(mut vals: Vec<f64>, tol: f64) -> Vec<f64> {
    if vals.is_empty() {
        return Vec::new();
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut groups: Vec<(f64, usize)> = Vec::new();
    for v in vals {
        if let Some((sum, cnt)) = groups.last_mut() {
            let mean = *sum / *cnt as f64;
            if (v - mean).abs() <= tol {
                *sum += v;
                *cnt += 1;
                continue;
            }
        }
        groups.push((v, 1));
    }
    groups.into_iter().map(|(s, c)| s / c as f64).collect()
}

fn interval_coverage_fraction(mut segs: Vec<[f64; 2]>, target0: f64, target1: f64) -> f64 {
    let span = target1 - target0;
    if span <= 1e-4 {
        return 0.0;
    }
    segs.retain(|&[a, b]| b > target0 && a < target1);
    if segs.is_empty() {
        return 0.0;
    }
    for s in &mut segs {
        s[0] = s[0].max(target0);
        s[1] = s[1].min(target1);
    }
    segs.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut covered = 0.0f64;
    let mut cur0 = segs[0][0];
    let mut cur1 = segs[0][1];
    for &[a, b] in segs.iter().skip(1) {
        if a <= cur1 + 1.5 {
            cur1 = cur1.max(b);
        } else {
            covered += (cur1 - cur0).max(0.0);
            cur0 = a;
            cur1 = b;
        }
    }
    covered += (cur1 - cur0).max(0.0);
    (covered / span).clamp(0.0, 1.0)
}

fn join_cell_spans(mut list: Vec<&TableCellSpan>) -> String {
    if list.is_empty() {
        return String::new();
    }
    // Sort top-to-bottom in PDF Y, grouping wrapped lines inside a cell cleanly.
    list.sort_by(|a, b| {
        let ay = a.y_pt + a.height_pt * 0.5;
        let by = b.y_pt + b.height_pt * 0.5;
        by.partial_cmp(&ay)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x_pt.partial_cmp(&b.x_pt).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut lines: Vec<(f64, f64, Vec<&TableCellSpan>)> = Vec::new();
    for sp in list {
        let cy = sp.y_pt + sp.height_pt.max(6.0) * 0.5;
        let h = sp.height_pt.clamp(6.0, 48.0);
        if let Some((ly, lh, vec)) = lines.last_mut() {
            let tol = (lh.max(h) * 0.55).max(4.5);
            if (*ly - cy).abs() <= tol {
                let n = vec.len() as f64;
                *ly = (*ly * n + cy) / (n + 1.0);
                *lh = (*lh * n + h) / (n + 1.0);
                vec.push(sp);
                continue;
            }
        }
        lines.push((cy, h, vec![sp]));
    }
    let mut out_parts = Vec::new();
    for (_, _, mut line) in lines {
        line.sort_by(|a, b| a.x_pt.partial_cmp(&b.x_pt).unwrap_or(std::cmp::Ordering::Equal));
        let line_txt: Vec<&str> = line.iter().map(|s| s.text.trim()).filter(|s| !s.is_empty()).collect();
        if !line_txt.is_empty() {
            out_parts.push(line_txt.join(" "));
        }
    }
    out_parts.join(" ")
}

fn detect_ruled_tables(
    page_idx: usize,
    spans: &[TableCellSpan],
    rules: &[TableRuleSegment],
    region_filter: Option<[f64; 4]>,
    explicit_region: bool,
    next_id: &mut u64,
    consumed: &mut [bool],
) -> Vec<ExtractedTable> {
    if rules.is_empty() || spans.is_empty() {
        return Vec::new();
    }
    let mut raw_h = Vec::new();
    let mut raw_v = Vec::new();
    for s in rules {
        let dx = (s.x1 - s.x0).abs();
        let dy = (s.y1 - s.y0).abs();
        if dy <= 2.0 && dx >= 8.0 {
            raw_h.push(HSeg {
                y: (s.y0 + s.y1) * 0.5,
                x0: s.x0.min(s.x1),
                x1: s.x0.max(s.x1),
            });
        } else if dx <= 2.0 && dy >= 6.0 {
            raw_v.push(VSeg {
                x: (s.x0 + s.x1) * 0.5,
                y0: s.y0.min(s.y1),
                y1: s.y0.max(s.y1),
            });
        }
    }

    let h_segs = consolidate_hsegs(&mut raw_h);
    let v_segs = consolidate_vsegs(&mut raw_v);
    let nh = h_segs.len();
    let nv = v_segs.len();
    if nh == 0 {
        return Vec::new();
    }

    let mut adj = vec![Vec::<usize>::new(); nh + nv];
    for (hi, h) in h_segs.iter().enumerate() {
        for (vi, v) in v_segs.iter().enumerate() {
            if v.x >= h.x0 - 3.0 && v.x <= h.x1 + 3.0 && h.y >= v.y0 - 3.0 && h.y <= v.y1 + 3.0 {
                adj[hi].push(nh + vi);
                adj[nh + vi].push(hi);
            }
        }
    }

    let mut visited = vec![false; nh + nv];
    let mut tables = Vec::new();
    let mut h_used_in_grid = vec![false; nh];

    for start in 0..nh {
        if visited[start] {
            continue;
        }
        let mut comp_h = Vec::new();
        let mut comp_v = Vec::new();
        let mut q = VecDeque::new();
        visited[start] = true;
        q.push_back(start);
        while let Some(u) = q.pop_front() {
            if u < nh {
                comp_h.push(u);
            } else {
                comp_v.push(u - nh);
            }
            for &nxt in &adj[u] {
                if !visited[nxt] {
                    visited[nxt] = true;
                    q.push_back(nxt);
                }
            }
        }

        if comp_h.len() < 2 || comp_v.len() < 2 {
            continue;
        }

        let mut xs = cluster_coords_asc(comp_v.iter().map(|&vi| v_segs[vi].x).collect(), 3.0);
        let mut ys_asc = cluster_coords_asc(comp_h.iter().map(|&hi| h_segs[hi].y).collect(), 3.0);
        if xs.len() < 2 || ys_asc.len() < 2 {
            continue;
        }
        let mut ys: Vec<f64> = ys_asc.drain(..).rev().collect();

        // Ignore full-page single decorative border frames (1x1 box with huge dimensions).
        if xs.len() == 2
            && ys.len() == 2
            && (xs[1] - xs[0]).abs() >= 520.0
            && (ys[0] - ys[1]).abs() >= 700.0
        {
            continue;
        }

        let x_min = xs[0];
        let x_max = *xs.last().unwrap_or(&x_min);
        let y_max = ys[0];
        let y_min = *ys.last().unwrap_or(&y_max);

        // Drop micro-sliver columns/rows (< 4pt) that contain no text spans.
        let mut i = 0;
        while xs.len() > 2 && i + 1 < xs.len() {
            if xs[i + 1] - xs[i] < 4.0 {
                let x_a = xs[i];
                let x_b = xs[i + 1];
                let has_text = spans.iter().enumerate().any(|(si, sp)| {
                    !consumed[si] && {
                        let cx = sp.x_pt + sp.width_pt * 0.5;
                        let cy = sp.y_pt + sp.height_pt * 0.5;
                        cx >= x_a && cx <= x_b && cy >= y_min - 2.0 && cy <= y_max + 2.0
                    }
                });
                if !has_text {
                    let mid = (x_a + x_b) * 0.5;
                    xs[i] = mid;
                    xs.remove(i + 1);
                    continue;
                }
            }
            i += 1;
        }
        let mut r = 0;
        while ys.len() > 2 && r + 1 < ys.len() {
            if ys[r] - ys[r + 1] < 4.0 {
                let y_top = ys[r];
                let y_bot = ys[r + 1];
                let has_text = spans.iter().enumerate().any(|(si, sp)| {
                    !consumed[si] && {
                        let cx = sp.x_pt + sp.width_pt * 0.5;
                        let cy = sp.y_pt + sp.height_pt * 0.5;
                        cy >= y_bot && cy <= y_top && cx >= x_min - 2.0 && cx <= x_max + 2.0
                    }
                });
                if !has_text {
                    let mid = (y_top + y_bot) * 0.5;
                    ys[r] = mid;
                    ys.remove(r + 1);
                    continue;
                }
            }
            r += 1;
        }

        let nrows = ys.len().saturating_sub(1);
        let ncols = xs.len().saturating_sub(1);
        if nrows == 0 || ncols == 0 || nrows * ncols < 2 {
            continue;
        }

        // Union adjacent cells where internal border line is absent -> merged cell detection.
        let mut uf = UnionFind::new(nrows * ncols);
        for rr in 0..nrows {
            let y_top = ys[rr];
            let y_bot = ys[rr + 1];
            for cc in 0..ncols {
                let idx = rr * ncols + cc;
                if cc + 1 < ncols {
                    let vx = xs[cc + 1];
                    let intervals: Vec<[f64; 2]> = comp_v
                        .iter()
                        .map(|&vi| v_segs[vi])
                        .filter(|v| (v.x - vx).abs() <= 3.0)
                        .map(|v| [v.y0, v.y1])
                        .collect();
                    if interval_coverage_fraction(intervals, y_bot, y_top) < 0.55 {
                        uf.union(idx, rr * ncols + cc + 1);
                    }
                }
                if rr + 1 < nrows {
                    let hy = ys[rr + 1];
                    let x_l = xs[cc];
                    let x_r = xs[cc + 1];
                    let intervals: Vec<[f64; 2]> = comp_h
                        .iter()
                        .map(|&hi| h_segs[hi])
                        .filter(|h| (h.y - hy).abs() <= 3.0)
                        .map(|h| [h.x0, h.x1])
                        .collect();
                    if interval_coverage_fraction(intervals, x_l, x_r) < 0.55 {
                        uf.union(idx, (rr + 1) * ncols + cc);
                    }
                }
            }
        }

        let mut comp_cells: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
        for rr in 0..nrows {
            for cc in 0..ncols {
                let root = uf.find(rr * ncols + cc);
                comp_cells.entry(root).or_default().push((rr, cc));
            }
        }

        let mut anchor_map = vec![vec![(0usize, 0usize); ncols]; nrows];
        for rr in 0..nrows {
            for cc in 0..ncols {
                anchor_map[rr][cc] = (rr, cc);
            }
        }
        let mut merges = Vec::new();
        for cells in comp_cells.values() {
            if cells.len() <= 1 {
                continue;
            }
            let min_r = cells.iter().map(|c| c.0).min().unwrap_or(0);
            let max_r = cells.iter().map(|c| c.0).max().unwrap_or(0);
            let min_c = cells.iter().map(|c| c.1).min().unwrap_or(0);
            let max_c = cells.iter().map(|c| c.1).max().unwrap_or(0);
            let rect_area = (max_r - min_r + 1) * (max_c - min_c + 1);
            if cells.len() == rect_area {
                merges.push(TableMergedCell {
                    row: min_r,
                    col: min_c,
                    rowspan: max_r - min_r + 1,
                    colspan: max_c - min_c + 1,
                });
                for &(rr, cc) in cells {
                    anchor_map[rr][cc] = (min_r, min_c);
                }
            } else {
                // Non-rectangular component: decompose row-by-row into valid horizontal merges.
                let mut by_row: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
                for &(rr, cc) in cells {
                    by_row.entry(rr).or_default().push(cc);
                }
                for (rr, mut cols_in_r) in by_row {
                    cols_in_r.sort_unstable();
                    let mut run_start = cols_in_r[0];
                    let mut prev = cols_in_r[0];
                    for &c in cols_in_r.iter().skip(1) {
                        if c == prev + 1 {
                            prev = c;
                        } else {
                            if prev > run_start {
                                merges.push(TableMergedCell {
                                    row: rr,
                                    col: run_start,
                                    rowspan: 1,
                                    colspan: prev - run_start + 1,
                                });
                                for cc in run_start..=prev {
                                    anchor_map[rr][cc] = (rr, run_start);
                                }
                            }
                            run_start = c;
                            prev = c;
                        }
                    }
                    if prev > run_start {
                        merges.push(TableMergedCell {
                            row: rr,
                            col: run_start,
                            rowspan: 1,
                            colspan: prev - run_start + 1,
                        });
                        for cc in run_start..=prev {
                            anchor_map[rr][cc] = (rr, run_start);
                        }
                    }
                }
            }
        }
        merges.sort_by_key(|m| (m.row, m.col));

        // Assign text spans inside this outlined table grid.
        let mut cell_buckets: Vec<Vec<Vec<usize>>> = vec![vec![Vec::new(); ncols]; nrows];
        let mut inside_indices = Vec::new();
        for (si, sp) in spans.iter().enumerate() {
            if consumed[si] || sp.text.trim().is_empty() {
                continue;
            }
            let cx = sp.x_pt + sp.width_pt * 0.5;
            let cy = sp.y_pt + sp.height_pt * 0.5;
            if cx < xs[0] - 2.0 || cx > xs[ncols] + 2.0 || cy < ys[nrows] - 2.0 || cy > ys[0] + 2.0 {
                continue;
            }
            let cc = (0..ncols)
                .find(|&c| cx <= xs[c + 1] + 1.0)
                .unwrap_or(ncols - 1);
            let rr = (0..nrows)
                .find(|&r| cy >= ys[r + 1] - 1.0)
                .unwrap_or(nrows - 1);
            let (ar, ac) = anchor_map[rr][cc];
            cell_buckets[ar][ac].push(si);
            inside_indices.push(si);
        }

        let mut non_empty = 0usize;
        let mut grid = vec![vec![String::new(); ncols]; nrows];
        for rr in 0..nrows {
            for cc in 0..ncols {
                if !cell_buckets[rr][cc].is_empty() {
                    non_empty += 1;
                    let list: Vec<&TableCellSpan> =
                        cell_buckets[rr][cc].iter().map(|&idx| &spans[idx]).collect();
                    grid[rr][cc] = join_cell_spans(list);
                }
            }
        }

        let ok_density = if explicit_region {
            !inside_indices.is_empty()
        } else {
            non_empty >= 2 && (nrows * ncols > 2 || non_empty == 2)
        };
        if !ok_density {
            continue;
        }

        for &hi in &comp_h {
            h_used_in_grid[hi] = true;
        }
        for si in inside_indices {
            consumed[si] = true;
        }

        let headers = grid.remove(0);
        let col_bounds_pt: Vec<[f64; 2]> = (0..ncols).map(|c| [xs[c], xs[c + 1]]).collect();
        let bounds = region_filter.unwrap_or([
            xs[0],
            ys[nrows],
            (xs[ncols] - xs[0]).max(1.0),
            (ys[0] - ys[nrows]).max(1.0),
        ]);
        let mut tbl = ExtractedTable {
            id: *next_id,
            title: format!("Table (Page {})", page_idx + 1),
            page_start: page_idx,
            page_end: page_idx,
            col_bounds_pt,
            headers,
            rows: grid,
            region_pt: Some(bounds),
            merged_pages: vec![page_idx],
            merges,
            detection_mode: TableDetectionMode::RuledOutline,
        };
        *next_id += 1;
        tbl.normalize_grid();
        tables.push(tbl);
    }

    // Horizontal-rules-only tables (booktabs style: 3+ stacked HSegs with overlapping X range).
    let mut rem_h: Vec<HSeg> = h_segs
        .iter()
        .enumerate()
        .filter(|&(hi, _)| !h_used_in_grid[hi])
        .map(|(_, &h)| h)
        .collect();
    if rem_h.len() >= 3 {
        rem_h.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal));
        let mut uf_h = UnionFind::new(rem_h.len());
        for i in 0..rem_h.len() {
            for j in (i + 1)..rem_h.len() {
                if (rem_h[i].y - rem_h[j].y).abs() > if explicit_region { 420.0 } else { 160.0 } {
                    continue;
                }
                let overlap = rem_h[i].x1.min(rem_h[j].x1) - rem_h[i].x0.max(rem_h[j].x0);
                let narrow = (rem_h[i].x1 - rem_h[i].x0).min(rem_h[j].x1 - rem_h[j].x0);
                if narrow > 1.0 && overlap >= narrow * 0.5 {
                    uf_h.union(i, j);
                }
            }
        }
        let mut h_groups: BTreeMap<usize, Vec<HSeg>> = BTreeMap::new();
        for (i, h) in rem_h.into_iter().enumerate() {
            h_groups.entry(uf_h.find(i)).or_default().push(h);
        }
        for mut grp in h_groups.into_values() {
            if grp.len() < 3 {
                continue;
            }
            grp.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal));
            let gx0 = grp.iter().map(|h| h.x0).fold(f64::INFINITY, f64::min);
            let gx1 = grp.iter().map(|h| h.x1).fold(f64::NEG_INFINITY, f64::max);
            let gy_top = grp[0].y;
            let gy_bot = grp.last().map(|h| h.y).unwrap_or(gy_top);

            let mut slice_bounds: Vec<[f64; 2]> = Vec::new();
            // Include tight header band immediately above top rule if text sits right above it.
            slice_bounds.push([gy_top, gy_top + 22.0]);
            for w in grp.windows(2) {
                slice_bounds.push([w[1].y, w[0].y]);
            }
            let mut local_bands: Vec<RowBand> = Vec::new();
            let mut local_indices: Vec<usize> = Vec::new();
            for &[s_bot, s_top] in &slice_bounds {
                let mut slice_spans = Vec::new();
                for (si, sp) in spans.iter().enumerate() {
                    if consumed[si] || sp.text.trim().is_empty() {
                        continue;
                    }
                    let cx = sp.x_pt + sp.width_pt * 0.5;
                    let cy = sp.y_pt + sp.height_pt * 0.5;
                    if cx >= gx0 - 6.0 && cx <= gx1 + 6.0 && cy >= s_bot && cy <= s_top && cy >= gy_bot - 2.0 {
                        slice_spans.push((si, sp.clone()));
                    }
                }
                if !slice_spans.is_empty() {
                    for (si, _) in &slice_spans {
                        local_indices.push(*si);
                    }
                    let only_spans: Vec<TableCellSpan> =
                        slice_spans.into_iter().map(|(_, sp)| sp).collect();
                    local_bands.extend(cluster_spans_into_rows(&only_spans));
                }
            }
            if local_bands.len() >= 2 {
                if let Some(mut tbl) =
                    build_table_from_rows(*next_id, page_idx, &local_bands, region_filter, TableDetectionMode::RuledOutline)
                {
                    if tbl.col_count() >= 2 || explicit_region {
                        *next_id += 1;
                        for si in local_indices {
                            consumed[si] = true;
                        }
                        tables.push(tbl);
                        continue;
                    }
                    // Discard ID advance if skipped
                    let _ = &mut tbl;
                }
            }
        }
    }

    tables
}

#[derive(Debug, Clone)]
struct RowBand {
    y_center: f64,
    avg_h: f64,
    spans: Vec<TableCellSpan>,
}

#[derive(Debug, Clone)]
struct CellFrag {
    text: String,
    x0: f64,
    x1: f64,
    height_pt: f64,
}

fn cluster_spans_into_rows(spans: &[TableCellSpan]) -> Vec<RowBand> {
    if spans.is_empty() {
        return Vec::new();
    }
    let mut sorted = spans.to_vec();
    // PDF Y increases upward, so top-of-page is largest Y.
    sorted.sort_by(|a, b| {
        let ay = a.y_pt + a.height_pt * 0.5;
        let by = b.y_pt + b.height_pt * 0.5;
        by.partial_cmp(&ay)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x_pt.partial_cmp(&b.x_pt).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut bands: Vec<RowBand> = Vec::new();
    for sp in sorted {
        let cy = sp.y_pt + sp.height_pt.max(6.0) * 0.5;
        let h = sp.height_pt.clamp(6.0, 48.0);
        if let Some(last) = bands.last_mut() {
            let tol = (last.avg_h.max(h) * 0.58).max(4.5);
            if (last.y_center - cy).abs() <= tol {
                let n = last.spans.len() as f64;
                last.y_center = (last.y_center * n + cy) / (n + 1.0);
                last.avg_h = (last.avg_h * n + h) / (n + 1.0);
                last.spans.push(sp);
                continue;
            }
        }
        bands.push(RowBand {
            y_center: cy,
            avg_h: h,
            spans: vec![sp],
        });
    }
    for b in &mut bands {
        b.spans
            .sort_by(|a, c| a.x_pt.partial_cmp(&c.x_pt).unwrap_or(std::cmp::Ordering::Equal));
    }
    bands
}

fn consolidate_row_fragments(row: &RowBand) -> Vec<CellFrag> {
    let word_gap = (row.avg_h * 0.48).clamp(4.0, 7.5);
    let mut frags: Vec<CellFrag> = Vec::new();
    for sp in &row.spans {
        let txt = sp.text.trim();
        if txt.is_empty() {
            continue;
        }
        let sx0 = sp.x_pt;
        let sx1 = sp.x_pt + sp.width_pt.max(4.0);
        if let Some(last) = frags.last_mut() {
            if sx0 - last.x1 <= word_gap {
                if !last.text.is_empty() {
                    last.text.push(' ');
                }
                last.text.push_str(txt);
                last.x1 = last.x1.max(sx1);
                last.height_pt = last.height_pt.max(sp.height_pt);
                continue;
            }
        }
        frags.push(CellFrag {
            text: txt.to_string(),
            x0: sx0,
            x1: sx1,
            height_pt: sp.height_pt.max(6.0),
        });
    }
    frags
}

fn infer_column_bounds_by_layout(rows_frags: &[Vec<CellFrag>]) -> Vec<[f64; 2]> {
    // Prefer intervals from multi-fragment rows so a single spanning header does not bridge real columns.
    let multi_rows: Vec<&Vec<CellFrag>> = rows_frags.iter().filter(|r| r.len() >= 2).collect();
    let sample_rows: Vec<&Vec<CellFrag>> = if !multi_rows.is_empty() {
        multi_rows
    } else {
        rows_frags.iter().collect()
    };

    let mut x_intervals: Vec<[f64; 2]> = Vec::new();
    for r in &sample_rows {
        for fr in *r {
            x_intervals.push([fr.x0, fr.x1]);
        }
    }
    if x_intervals.is_empty() {
        return Vec::new();
    }
    x_intervals.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));

    // Estimate median font height for spacing tolerance.
    let mut heights: Vec<f64> = rows_frags
        .iter()
        .flatten()
        .map(|f| f.height_pt)
        .collect();
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med_h = heights.get(heights.len() / 2).copied().unwrap_or(11.0);
    let merge_gap = (med_h * 0.45).clamp(3.5, 6.0);

    let mut merged: Vec<[f64; 2]> = Vec::new();
    for iv in x_intervals {
        if let Some(last) = merged.last_mut() {
            if iv[0] <= last[1] + merge_gap {
                last[1] = last[1].max(iv[1]);
                continue;
            }
        }
        merged.push(iv);
    }

    // Refine single wide bucket using left/right/center alignment clusters when columns are tight.
    if merged.len() <= 1 {
        let mut x_starts: Vec<f64> = Vec::new();
        for r in &sample_rows {
            if r.len() >= 2 {
                for fr in *r {
                    x_starts.push(fr.x0);
                }
            }
        }
        let centers = cluster_coords_asc(x_starts, 18.0);
        if centers.len() >= 2 {
            let mut out = Vec::new();
            for (idx, &x0) in centers.iter().enumerate() {
                let next_x0 = centers
                    .get(idx + 1)
                    .map(|n| n - 4.0)
                    .unwrap_or(merged[0][1].max(x0 + 40.0));
                out.push([x0 - 2.0, next_x0.max(x0 + 18.0)]);
            }
            return out;
        }
    }

    // Split any wide bucket at clear interior whitespace valleys (e.g. a spanning header over 2+ aligned columns).
    if sample_rows.len() >= 3 {
        let mut refined: Vec<[f64; 2]> = Vec::new();
        for [b0, b1] in merged {
            let min_x = b0.floor() as i32;
            let max_x = b1.ceil() as i32;
            let span = (max_x - min_x).max(1) as usize;
            if span < 36 || span > 4000 {
                refined.push([b0, b1]);
                continue;
            }
            let mut cov = vec![0usize; span];
            for r in &sample_rows {
                for fr in *r {
                    if fr.x1 < b0 || fr.x0 > b1 {
                        continue;
                    }
                    let a = ((fr.x0.max(b0).floor() as i32) - min_x).max(0) as usize;
                    let b = ((fr.x1.min(b1).ceil() as i32) - min_x).min(span as i32) as usize;
                    for bin in cov.iter_mut().take(b).skip(a) {
                        *bin += 1;
                    }
                }
            }
            let max_cross = (sample_rows.len() / 3).max(1);
            let mut sub_cols: Vec<[f64; 2]> = Vec::new();
            let mut in_col = false;
            let mut col_start = 0usize;
            let mut low_run = 0usize;
            for (i, &c) in cov.iter().enumerate() {
                if c > max_cross {
                    if !in_col {
                        in_col = true;
                        col_start = i;
                    }
                    low_run = 0;
                } else if in_col {
                    low_run += 1;
                    if low_run >= 6 {
                        let col_end = i + 1 - low_run;
                        if col_end > col_start {
                            sub_cols.push([
                                min_x as f64 + col_start as f64,
                                min_x as f64 + col_end as f64,
                            ]);
                        }
                        in_col = false;
                    }
                }
            }
            if in_col {
                sub_cols.push([min_x as f64 + col_start as f64, b1]);
            }
            if sub_cols.len() >= 2 {
                refined.extend(sub_cols);
            } else {
                refined.push([b0, b1]);
            }
        }
        return refined;
    }

    merged
}

fn fold_wrapped_continuation_rows(
    bands: &[RowBand],
    frags: &mut Vec<Vec<CellFrag>>,
    col_bounds: &[[f64; 2]],
) -> Vec<bool> {
    let mut keep = vec![true; frags.len()];
    if frags.len() <= 2 || col_bounds.len() < 2 {
        return keep;
    }
    let mut counts: Vec<usize> = frags.iter().map(|r| r.len()).collect();
    counts.sort_unstable();
    let typical = counts[counts.len() / 2].max(2);
    let first_col_end = col_bounds[0][1];

    let mut last_kept = 0usize;
    for ri in 1..frags.len() {
        let cur = &frags[ri];
        if cur.is_empty() {
            keep[ri] = false;
            continue;
        }
        let dy = (bands[last_kept].y_center - bands[ri].y_center).abs();
        let tight_dy = dy <= (bands[last_kept].avg_h.max(bands[ri].avg_h) * 1.45).max(16.0);
        let starts_after_first_col = cur[0].x0 > first_col_end + 4.0;
        let only_continuation_cols = cur.len() < typical && starts_after_first_col;
        if ri >= 2 && tight_dy && only_continuation_cols {
            let moved = cur.clone();
            frags[last_kept].extend(moved);
            frags[ri].clear();
            keep[ri] = false;
        } else {
            last_kept = ri;
        }
    }
    keep
}

fn assign_frags_row_cells(
    row_idx: usize,
    frags: &[CellFrag],
    col_bounds: &[[f64; 2]],
    merges: &mut Vec<TableMergedCell>,
) -> Vec<String> {
    let cols = col_bounds.len().max(1);
    let mut cells: Vec<Vec<&CellFrag>> = vec![Vec::new(); cols];
    let mut occupied = vec![false; cols];

    for fr in frags {
        let cx = (fr.x0 + fr.x1) * 0.5;
        let mut best_col = 0usize;
        let mut best_score = f64::INFINITY;
        for (ci, &[c0, c1]) in col_bounds.iter().enumerate() {
            let overlap = fr.x1.min(c1) - fr.x0.max(c0);
            let dist = if overlap >= 0.0 {
                -overlap
            } else {
                let cc = (c0 + c1) * 0.5;
                (cx - cc).abs()
            };
            if dist < best_score {
                best_score = dist;
                best_col = ci;
            }
        }
        occupied[best_col] = true;
        cells[best_col].push(fr);
    }

    // Detect borderless horizontal colspan when a single fragment cleanly bridges 2+ columns.
    for fr in frags {
        let covered: Vec<usize> = col_bounds
            .iter()
            .enumerate()
            .filter_map(|(ci, &[c0, c1])| {
                let cw = (c1 - c0).max(4.0);
                let ov = (fr.x1.min(c1) - fr.x0.max(c0)).max(0.0);
                (ov / cw >= 0.35).then_some(ci)
            })
            .collect();
        if covered.len() >= 2 {
            let c0 = *covered.first().unwrap_or(&0);
            let c1 = *covered.last().unwrap_or(&0);
            if c1 > c0
                && (c0..=c1).all(|ci| {
                    cells[ci].len() <= 1
                        && cells[ci].first().map_or(true, |existing| existing.x0 == fr.x0 && existing.x1 == fr.x1)
                })
            {
                // Move fragment to anchor column c0 and clear slave columns.
                let anchor_list: Vec<&CellFrag> = (c0..=c1)
                    .flat_map(|ci| cells[ci].iter().copied())
                    .filter(|f| f.x0 == fr.x0 && f.x1 == fr.x1)
                    .take(1)
                    .collect();
                for ci in c0..=c1 {
                    cells[ci].retain(|f| !(f.x0 == fr.x0 && f.x1 == fr.x1));
                }
                cells[c0].extend(anchor_list);
                merges.push(TableMergedCell {
                    row: row_idx,
                    col: c0,
                    rowspan: 1,
                    colspan: c1 - c0 + 1,
                });
            }
        }
    }

    cells
        .into_iter()
        .map(|mut list| {
            list.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
            let joined: Vec<&str> = list.iter().map(|s| s.text.trim()).collect();
            joined.join(" ")
        })
        .collect()
}

fn build_table_from_rows(
    id: u64,
    page_index: usize,
    rows_chunk: &[RowBand],
    region_pt: Option<[f64; 4]>,
    detection_mode: TableDetectionMode,
) -> Option<ExtractedTable> {
    if rows_chunk.is_empty() {
        return None;
    }
    let mut row_frags: Vec<Vec<CellFrag>> =
        rows_chunk.iter().map(consolidate_row_fragments).collect();
    let col_bounds = infer_column_bounds_by_layout(&row_frags);
    if col_bounds.is_empty() {
        return None;
    }

    let keep = fold_wrapped_continuation_rows(rows_chunk, &mut row_frags, &col_bounds);
    let kept_rows: Vec<Vec<CellFrag>> = row_frags
        .into_iter()
        .zip(keep)
        .filter_map(|(fr, k)| k.then_some(fr))
        .collect();

    let mut merges = Vec::new();
    let mut grid: Vec<Vec<String>> = Vec::new();
    for frags in &kept_rows {
        let g_idx = grid.len();
        let row_cells = assign_frags_row_cells(g_idx, frags, &col_bounds, &mut merges);
        if row_cells.iter().any(|c| !c.trim().is_empty()) {
            grid.push(row_cells);
        } else {
            merges.retain(|m| m.row != g_idx);
        }
    }
    if grid.is_empty() {
        return None;
    }

    let headers = grid.remove(0);
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for rb in rows_chunk {
        for sp in &rb.spans {
            min_x = min_x.min(sp.x_pt);
            max_x = max_x.max(sp.x_pt + sp.width_pt.max(2.0));
            min_y = min_y.min(sp.y_pt);
            max_y = max_y.max(sp.y_pt + sp.height_pt.max(2.0));
        }
    }
    let bounds = region_pt.unwrap_or([
        min_x,
        min_y,
        (max_x - min_x).max(1.0),
        (max_y - min_y).max(1.0),
    ]);
    let mut tbl = ExtractedTable {
        id,
        title: format!("Table (Page {})", page_index + 1),
        page_start: page_index,
        page_end: page_index,
        col_bounds_pt: col_bounds,
        headers,
        rows: grid,
        region_pt: Some(bounds),
        merged_pages: vec![page_index],
        merges,
        detection_mode,
    };
    tbl.normalize_grid();
    Some(tbl)
}

fn columns_compatible(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let mut aligned = 0usize;
    for (ca, cb) in a.iter().zip(b.iter()) {
        if (ca[0] - cb[0]).abs() <= 32.0 {
            aligned += 1;
        }
    }
    aligned * 2 >= a.len()
}

/// Stitch `next` onto `base`, optionally skipping a duplicate continuation header row.
pub fn stitch_tables(base: &mut ExtractedTable, next: &ExtractedTable, skip_duplicate_header: bool) {
    base.normalize_grid();
    let mut next_norm = next.clone();
    next_norm.normalize_grid();

    let cols = base.col_count().max(next_norm.col_count());
    let base_rows_before = base.rows.len();
    while base.headers.len() < cols {
        base.headers.push(format!("Col {}", base.headers.len() + 1));
    }
    for r in &mut base.rows {
        while r.len() < cols {
            r.push(String::new());
        }
    }

    let is_dup_header = skip_duplicate_header
        && base
            .headers
            .iter()
            .zip(next_norm.headers.iter())
            .all(|(x, y)| x.trim().eq_ignore_ascii_case(y.trim()));

    let kept_next_header = !is_dup_header && next_norm.headers.iter().any(|h| !h.trim().is_empty());
    if kept_next_header {
        let mut hdr_row = next_norm.headers.clone();
        while hdr_row.len() < cols {
            hdr_row.push(String::new());
        }
        base.rows.push(hdr_row);
    }

    for mut r in next_norm.rows {
        while r.len() < cols {
            r.push(String::new());
        }
        base.rows.push(r);
    }

    for mut m in next_norm.merges {
        if is_dup_header {
            if m.row == 0 {
                continue;
            }
            m.row += base_rows_before;
        } else if kept_next_header {
            m.row += base_rows_before + 1;
        } else {
            if m.row == 0 {
                continue;
            }
            m.row += base_rows_before;
        }
        base.merges.push(m);
    }

    base.page_start = base.page_start.min(next_norm.page_start);
    base.page_end = base.page_end.max(next_norm.page_end);
    for p in next_norm.merged_pages {
        if !base.merged_pages.contains(&p) {
            base.merged_pages.push(p);
        }
    }
    base.merged_pages.sort();
    base.title = if base.page_start == base.page_end {
        format!("Table (Page {})", base.page_start + 1)
    } else {
        format!("Table (Pages {}-{})", base.page_start + 1, base.page_end + 1)
    };
    base.normalize_grid();
}

/// Detects spreadsheet / tabular regions using vector rule outlines + merged-cell recovery first,
/// then falls back to layout/alignment/distance heuristics on remaining text spans.
pub fn extract_tables_from_runs_and_rules(
    pages_data: &[(usize, Vec<TableCellSpan>, Vec<TableRuleSegment>)],
    region_filter: Option<[f64; 4]>,
    merge_multipage: bool,
    explicit_region: bool,
) -> Vec<ExtractedTable> {
    let mut per_page_tables: Vec<ExtractedTable> = Vec::new();
    let mut next_id = 1u64;

    for (page_idx, raw_spans, raw_rules) in pages_data {
        let filtered_spans: Vec<TableCellSpan> = raw_spans
            .iter()
            .filter(|sp| !sp.text.trim().is_empty())
            .filter(|sp| region_filter.map_or(true, |r| spans_intersect_region(sp, r)))
            .cloned()
            .collect();
        if filtered_spans.is_empty() {
            continue;
        }

        let filtered_rules = match region_filter {
            Some(r) => filter_rule_segments(raw_rules, r),
            None => raw_rules.clone(),
        };

        let mut consumed = vec![false; filtered_spans.len()];
        let ruled_tables = detect_ruled_tables(
            *page_idx,
            &filtered_spans,
            &filtered_rules,
            region_filter,
            explicit_region,
            &mut next_id,
            &mut consumed,
        );
        per_page_tables.extend(ruled_tables);

        // Fallback to layout/alignment/distance heuristic for spans outside ruled outlines.
        let remaining_spans: Vec<TableCellSpan> = filtered_spans
            .into_iter()
            .zip(consumed)
            .filter_map(|(sp, c)| (!c).then_some(sp))
            .collect();
        if remaining_spans.is_empty() {
            continue;
        }

        let bands = cluster_spans_into_rows(&remaining_spans);
        if explicit_region {
            if let Some(tbl) = build_table_from_rows(
                next_id,
                *page_idx,
                &bands,
                region_filter,
                TableDetectionMode::LayoutHeuristic,
            ) {
                next_id += 1;
                per_page_tables.push(tbl);
            }
            continue;
        }

        // Auto-detect contiguous blocks of rows with >= 2 separated cell fragments.
        let mut cur_chunk: Vec<RowBand> = Vec::new();
        for band in bands {
            let frag_count = consolidate_row_fragments(&band).len();
            let multi_cell = frag_count >= 2;
            let fits_cur_gap = cur_chunk.last().map_or(true, |prev| {
                (prev.y_center - band.y_center).abs()
                    <= (prev.avg_h.max(band.avg_h) * 3.2).max(36.0)
            });
            if multi_cell && fits_cur_gap {
                cur_chunk.push(band);
            } else {
                if cur_chunk.len() >= 2 {
                    if let Some(tbl) = build_table_from_rows(
                        next_id,
                        *page_idx,
                        &cur_chunk,
                        None,
                        TableDetectionMode::LayoutHeuristic,
                    ) {
                        if tbl.col_count() >= 2 {
                            next_id += 1;
                            per_page_tables.push(tbl);
                        }
                    }
                }
                cur_chunk.clear();
                if multi_cell {
                    cur_chunk.push(band);
                }
            }
        }
        if cur_chunk.len() >= 2 {
            if let Some(tbl) = build_table_from_rows(
                next_id,
                *page_idx,
                &cur_chunk,
                None,
                TableDetectionMode::LayoutHeuristic,
            ) {
                if tbl.col_count() >= 2 {
                    next_id += 1;
                    per_page_tables.push(tbl);
                }
            }
        }
    }

    per_page_tables.sort_by(|a, b| {
        a.page_start.cmp(&b.page_start).then_with(|| {
            let ay = a.region_pt.map(|r| r[1] + r[3]).unwrap_or(0.0);
            let by = b.region_pt.map(|r| r[1] + r[3]).unwrap_or(0.0);
            by.partial_cmp(&ay).unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    if !merge_multipage || per_page_tables.len() <= 1 {
        return per_page_tables;
    }

    let mut stitched: Vec<ExtractedTable> = Vec::new();
    for tbl in per_page_tables {
        if let Some(prev) = stitched.last_mut() {
            let consecutive = tbl.page_start == prev.page_end + 1 || tbl.page_start == prev.page_end;
            let compat = columns_compatible(&prev.col_bounds_pt, &tbl.col_bounds_pt);
            if consecutive && compat {
                stitch_tables(prev, &tbl, true);
                continue;
            }
        }
        stitched.push(tbl);
    }
    stitched
}

/// Detects spreadsheet / tabular regions across 1+ pages (layout heuristic convenience wrapper).
pub fn extract_tables_from_runs(
    pages_runs: &[(usize, Vec<TableCellSpan>)],
    region_filter: Option<[f64; 4]>,
    merge_multipage: bool,
    explicit_region: bool,
) -> Vec<ExtractedTable> {
    let adapted: Vec<(usize, Vec<TableCellSpan>, Vec<TableRuleSegment>)> = pages_runs
        .iter()
        .map(|(p, spans)| (*p, spans.clone(), Vec::new()))
        .collect();
    extract_tables_from_runs_and_rules(&adapted, region_filter, merge_multipage, explicit_region)
}

fn escape_csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn table_to_csv(t: &ExtractedTable) -> String {
    let mut lines = Vec::new();
    lines.push(
        t.headers
            .iter()
            .map(|c| escape_csv_cell(c))
            .collect::<Vec<_>>()
            .join(","),
    );
    for r in &t.rows {
        lines.push(
            r.iter()
                .map(|c| escape_csv_cell(c))
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    lines.join("\n")
}

pub fn table_to_tsv(t: &ExtractedTable) -> String {
    let sanitize = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    let mut lines = Vec::new();
    lines.push(
        t.headers
            .iter()
            .map(|c| sanitize(c))
            .collect::<Vec<_>>()
            .join("\t"),
    );
    for r in &t.rows {
        lines.push(
            r.iter()
                .map(|c| sanitize(c))
                .collect::<Vec<_>>()
                .join("\t"),
        );
    }
    lines.join("\n")
}

pub fn table_to_markdown(t: &ExtractedTable) -> String {
    let cols = t.col_count();
    let esc = |s: &str| s.replace('|', "\\|").replace(['\r', '\n'], " ");
    let mut out = Vec::new();
    let hdr: Vec<String> = (0..cols)
        .map(|i| esc(t.headers.get(i).map(|s| s.as_str()).unwrap_or("")))
        .collect();
    out.push(format!("| {} |", hdr.join(" | ")));
    out.push(format!("| {} |", vec!["---"; cols].join(" | ")));
    for r in &t.rows {
        let cells: Vec<String> = (0..cols)
            .map(|i| esc(r.get(i).map(|s| s.as_str()).unwrap_or("")))
            .collect();
        out.push(format!("| {} |", cells.join(" | ")));
    }
    out.join("\n")
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

pub fn table_to_html(t: &ExtractedTable) -> String {
    let cols = t.col_count();
    let total_rows = 1 + t.rows.len();
    let mut anchors: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    let mut covered: BTreeSet<(usize, usize)> = BTreeSet::new();
    for m in &t.merges {
        if m.row >= total_rows || m.col >= cols {
            continue;
        }
        let rs = m.rowspan.max(1).min(total_rows - m.row);
        let cs = m.colspan.max(1).min(cols - m.col);
        if rs > 1 || cs > 1 {
            anchors.insert((m.row, m.col), (rs, cs));
            for rr in m.row..m.row + rs {
                for cc in m.col..m.col + cs {
                    if rr != m.row || cc != m.col {
                        covered.insert((rr, cc));
                    }
                }
            }
        }
    }

    let mut out = String::from("<table>\n  <thead>\n    <tr>");
    for ci in 0..cols {
        if covered.contains(&(0, ci)) {
            continue;
        }
        let val = t.headers.get(ci).map(|s| s.as_str()).unwrap_or("");
        let span_attrs = match anchors.get(&(0, ci)) {
            Some(&(rs, cs)) => {
                let mut a = String::new();
                if cs > 1 {
                    a.push_str(&format!(" colspan=\"{cs}\""));
                }
                if rs > 1 {
                    a.push_str(&format!(" rowspan=\"{rs}\""));
                }
                a
            }
            None => String::new(),
        };
        out.push_str(&format!("<th{span_attrs}>{}</th>", xml_escape(val)));
    }
    out.push_str("</tr>\n  </thead>\n  <tbody>\n");
    for (ri, row) in t.rows.iter().enumerate() {
        let gr = ri + 1;
        out.push_str("    <tr>");
        for ci in 0..cols {
            if covered.contains(&(gr, ci)) {
                continue;
            }
            let val = row.get(ci).map(|s| s.as_str()).unwrap_or("");
            let span_attrs = match anchors.get(&(gr, ci)) {
                Some(&(rs, cs)) => {
                    let mut a = String::new();
                    if cs > 1 {
                        a.push_str(&format!(" colspan=\"{cs}\""));
                    }
                    if rs > 1 {
                        a.push_str(&format!(" rowspan=\"{rs}\""));
                    }
                    a
                }
                None => String::new(),
            };
            out.push_str(&format!("<td{span_attrs}>{}</td>", xml_escape(val)));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("  </tbody>\n</table>");
    out
}

pub fn table_to_json(t: &ExtractedTable) -> String {
    let records: Vec<BTreeMap<String, String>> = t
        .rows
        .iter()
        .map(|row| {
            let mut obj = BTreeMap::new();
            for (ci, hdr) in t.headers.iter().enumerate() {
                let key = if hdr.trim().is_empty() {
                    format!("col_{}", ci + 1)
                } else {
                    hdr.clone()
                };
                obj.insert(key, row.get(ci).cloned().unwrap_or_default());
            }
            obj
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "title": t.title,
        "detection_mode": t.detection_mode,
        "page_start": t.page_start + 1,
        "page_end": t.page_end + 1,
        "headers": t.headers,
        "merges": t.merges,
        "rows": records,
    }))
    .unwrap_or_else(|_| "{}".into())
}

fn col_letters(mut idx_1based: usize) -> String {
    let mut chars = Vec::new();
    while idx_1based > 0 {
        let rem = (idx_1based - 1) % 26;
        chars.push((b'A' + rem as u8) as char);
        idx_1based = (idx_1based - 1) / 26;
    }
    chars.into_iter().rev().collect()
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn deflate_raw(data: &[u8]) -> Vec<u8> {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_else(|_| data.to_vec())
}

fn write_zip_store_or_deflate(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut central = Vec::new();
    for &(name, raw) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(raw);
        let compressed = deflate_raw(raw);
        let (method, payload): (u16, &[u8]) = if compressed.len() < raw.len() {
            (8, &compressed)
        } else {
            (0, raw)
        };
        let local_offset = archive.len() as u32;

        archive.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        archive.extend_from_slice(&20u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&method.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0x5421u16.to_le_bytes());
        archive.extend_from_slice(&crc.to_le_bytes());
        archive.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        archive.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        archive.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(name_bytes);
        archive.extend_from_slice(payload);

        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x5421u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        central.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let central_offset = archive.len() as u32;
    let central_size = central.len() as u32;
    archive.extend_from_slice(&central);

    archive.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes());
    archive.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    archive.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    archive.extend_from_slice(&central_size.to_le_bytes());
    archive.extend_from_slice(&central_offset.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes());
    archive
}

fn build_worksheet_xml(t: &ExtractedTable) -> String {
    let mut sheet = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
        <sheetData>",
    );
    let mut all_rows: Vec<&[String]> = Vec::with_capacity(1 + t.rows.len());
    all_rows.push(&t.headers);
    for r in &t.rows {
        all_rows.push(r);
    }
    for (ri, row) in all_rows.iter().enumerate() {
        let r1 = ri + 1;
        sheet.push_str(&format!("<row r=\"{r1}\">"));
        for (ci, val) in row.iter().enumerate() {
            let coord = format!("{}{}", col_letters(ci + 1), r1);
            let trimmed = val.trim();
            if let Ok(num) = trimmed.parse::<f64>() {
                if num.is_finite() {
                    sheet.push_str(&format!("<c r=\"{coord}\"><v>{trimmed}</v></c>"));
                    continue;
                }
            }
            sheet.push_str(&format!(
                "<c r=\"{coord}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                xml_escape(val)
            ));
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData>");

    let cols = t.col_count();
    let total_rows = 1 + t.rows.len();
    let valid_merges: Vec<String> = t
        .merges
        .iter()
        .filter_map(|m| {
            if m.row >= total_rows || m.col >= cols {
                return None;
            }
            let rs = m.rowspan.max(1).min(total_rows - m.row);
            let cs = m.colspan.max(1).min(cols - m.col);
            if rs <= 1 && cs <= 1 {
                return None;
            }
            let start = format!("{}{}", col_letters(m.col + 1), m.row + 1);
            let end = format!("{}{}", col_letters(m.col + cs), m.row + rs);
            Some(format!("<mergeCell ref=\"{start}:{end}\"/>"))
        })
        .collect();
    if !valid_merges.is_empty() {
        sheet.push_str(&format!("<mergeCells count=\"{}\">", valid_merges.len()));
        for tag in valid_merges {
            sheet.push_str(&tag);
        }
        sheet.push_str("</mergeCells>");
    }

    sheet.push_str("</worksheet>");
    sheet
}

/// Generates a minimal valid OOXML `.xlsx` workbook in pure Rust (no C dependencies).
pub fn table_to_xlsx_bytes(tables: &[&ExtractedTable]) -> Vec<u8> {
    let fallback_table = ExtractedTable {
        id: 1,
        title: "Sheet1".into(),
        page_start: 0,
        page_end: 0,
        col_bounds_pt: vec![],
        headers: vec!["Empty".into()],
        rows: vec![],
        region_pt: None,
        merged_pages: vec![],
        merges: vec![],
        detection_mode: TableDetectionMode::LayoutHeuristic,
    };
    let list: Vec<&ExtractedTable> = if tables.is_empty() {
        vec![&fallback_table]
    } else {
        tables.to_vec()
    };

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>",
    );
    let mut wb = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>",
    );
    let mut wb_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );

    let mut sheet_xmls: Vec<(String, String)> = Vec::new();
    let mut used_names: BTreeSet<String> = BTreeSet::new();
    for (idx, tbl) in list.iter().enumerate() {
        let sid = idx + 1;
        let path = format!("xl/worksheets/sheet{sid}.xml");
        content_types.push_str(&format!(
            "<Override PartName=\"/{path}\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
        let mut sname: String = tbl
            .title
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
            .take(28)
            .collect();
        if sname.trim().is_empty() {
            sname = format!("Sheet{sid}");
        }
        while used_names.contains(&sname) {
            sname = format!("{}_{}", &sname.chars().take(24).collect::<String>(), sid);
        }
        used_names.insert(sname.clone());
        wb.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{sid}\" r:id=\"rId{sid}\"/>",
            xml_escape(&sname)
        ));
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{sid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{sid}.xml\"/>"
        ));
        sheet_xmls.push((path, build_worksheet_xml(tbl)));
    }

    content_types.push_str("</Types>");
    wb.push_str("</sheets></workbook>");
    wb_rels.push_str("</Relationships>");

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
        </Relationships>";

    let mut owned: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), content_types.into_bytes()),
        ("_rels/.rels".into(), root_rels.as_bytes().to_vec()),
        ("xl/workbook.xml".into(), wb.into_bytes()),
        ("xl/_rels/workbook.xml.rels".into(), wb_rels.into_bytes()),
    ];
    for (p, xml) in sheet_xmls {
        owned.push((p, xml.into_bytes()));
    }
    let refs: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    write_zip_store_or_deflate(&refs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(page: usize, text: &str, x: f64, y: f64, w: f64) -> TableCellSpan {
        TableCellSpan {
            page_index: page,
            text: text.into(),
            x_pt: x,
            y_pt: y,
            width_pt: w,
            height_pt: 11.0,
        }
    }

    fn rule(x0: f64, y0: f64, x1: f64, y1: f64) -> TableRuleSegment {
        TableRuleSegment { x0, y0, x1, y1 }
    }

    #[test]
    fn extracts_and_stitches_multipage_tables_and_exports_xlsx() {
        let p0 = vec![
            span(0, "Item", 50.0, 700.0, 40.0),
            span(0, "Qty", 180.0, 700.0, 30.0),
            span(0, "Price", 280.0, 700.0, 45.0),
            span(0, "Widget", 50.0, 680.0, 50.0),
            span(0, "2", 180.0, 680.0, 12.0),
            span(0, "19.50", 280.0, 680.0, 35.0),
        ];
        let p1 = vec![
            // Repeated header row on continuation page
            span(1, "Item", 52.0, 700.0, 40.0),
            span(1, "Qty", 181.0, 700.0, 30.0),
            span(1, "Price", 279.0, 700.0, 45.0),
            span(1, "Sprocket", 52.0, 680.0, 60.0),
            span(1, "5", 181.0, 680.0, 12.0),
            span(1, "42.00", 279.0, 680.0, 35.0),
        ];

        let tables = extract_tables_from_runs(&[(0, p0), (1, p1)], None, true, false);
        assert_eq!(tables.len(), 1);
        let t = &tables[0];
        assert_eq!(t.page_start, 0);
        assert_eq!(t.page_end, 1);
        assert_eq!(t.headers, vec!["Item", "Qty", "Price"]);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[0], vec!["Widget", "2", "19.50"]);
        assert_eq!(t.rows[1], vec!["Sprocket", "5", "42.00"]);

        let csv = table_to_csv(t);
        assert!(csv.contains("Widget,2,19.50"));
        assert!(table_to_markdown(t).contains("| --- | --- | --- |"));
        assert!(table_to_json(t).contains("\"Sprocket\""));
        let xlsx = table_to_xlsx_bytes(&[t]);
        assert!(xlsx.starts_with(b"PK\x03\x04"));
        assert!(xlsx
            .windows(b"xl/worksheets/sheet1.xml".len())
            .any(|w| w == b"xl/worksheets/sheet1.xml"));
    }

    #[test]
    fn detects_ruled_table_with_colspan_and_rowspan_merges() {
        // 3 columns: X = [50, 150, 260, 360]
        // 3 rows:    Y = [700, 675, 650, 625]
        // Row 0: col 0 ("Group") + col 1..2 merged ("Q1-Q2 Metrics", no divider at x=260 between y=675..700)
        // Row 1..2: col 0 merged vertically ("Region North", no horizontal divider between x=50..150 at y=650)
        let rules = vec![
            // Outer border
            rule(50.0, 700.0, 360.0, 700.0),
            rule(50.0, 625.0, 360.0, 625.0),
            rule(50.0, 625.0, 50.0, 700.0),
            rule(360.0, 625.0, 360.0, 700.0),
            // Horizontal rule below header row (full width)
            rule(50.0, 675.0, 360.0, 675.0),
            // Partial horizontal rule between row 1 and row 2 (only cols 1..2 -> col 0 merges vertically!)
            rule(150.0, 650.0, 360.0, 650.0),
            // Vertical rule at x=150 (full height)
            rule(150.0, 625.0, 150.0, 700.0),
            // Partial vertical rule at x=260 (only rows 1..2 -> header cols 1..2 merge horizontally!)
            rule(260.0, 625.0, 260.0, 675.0),
        ];

        let spans = vec![
            span(0, "Group", 60.0, 682.0, 40.0),
            span(0, "Q1-Q2 Metrics", 210.0, 682.0, 90.0),
            span(0, "North", 65.0, 645.0, 40.0),
            span(0, "100", 180.0, 658.0, 24.0),
            span(0, "120", 290.0, 658.0, 24.0),
            span(0, "140", 180.0, 632.0, 24.0),
            span(0, "160", 290.0, 632.0, 24.0),
        ];

        let tables = extract_tables_from_runs_and_rules(&[(0, spans, rules)], None, false, false);
        assert_eq!(tables.len(), 1);
        let t = &tables[0];
        assert_eq!(t.detection_mode, TableDetectionMode::RuledOutline);
        assert_eq!(t.col_count(), 3);
        assert_eq!(t.headers, vec!["Group", "Q1-Q2 Metrics", ""]);
        assert_eq!(t.rows[0], vec!["North", "100", "120"]);
        assert_eq!(t.rows[1], vec!["", "140", "160"]);
        assert!(t.merges.contains(&TableMergedCell {
            row: 0,
            col: 1,
            rowspan: 1,
            colspan: 2,
        }));
        assert!(t.merges.contains(&TableMergedCell {
            row: 1,
            col: 0,
            rowspan: 2,
            colspan: 1,
        }));

        let html = table_to_html(t);
        assert!(html.contains("colspan=\"2\""));
        assert!(html.contains("rowspan=\"2\""));

        let sheet_xml = build_worksheet_xml(t);
        assert!(sheet_xml.contains("<mergeCells count=\"2\">"));
        assert!(sheet_xml.contains("ref=\"B1:C1\""));
        assert!(sheet_xml.contains("ref=\"A2:A3\""));
    }

    #[test]
    fn borderless_layout_handles_alignment_wrapped_lines_and_colspan() {
        // Spanning title/group row across col 1 & col 2, plus left-aligned col 0, right-aligned numbers,
        // and a wrapped continuation line under col 1 without repeating col 0.
        let spans = vec![
            span(0, "Category", 40.0, 720.0, 52.0),
            span(0, "2026 Performance Summary", 160.0, 720.0, 175.0),
            span(0, "Servers", 40.0, 700.0, 44.0),
            span(0, "High uptime cluster", 155.0, 700.0, 105.0),
            span(0, "99.9%", 305.0, 700.0, 32.0),
            // Wrapped continuation line (y gap = 11 pt, left of col 0 empty)
            span(0, "with auto failover", 155.0, 689.0, 96.0),
            span(0, "Storage", 40.0, 668.0, 44.0),
            span(0, "NVMe array", 155.0, 668.0, 70.0),
            span(0, "4.2 TB", 300.0, 668.0, 37.0),
        ];

        let tables = extract_tables_from_runs_and_rules(&[(0, spans, vec![])], None, false, true);
        assert_eq!(tables.len(), 1);
        let t = &tables[0];
        assert_eq!(t.detection_mode, TableDetectionMode::LayoutHeuristic);
        assert_eq!(t.col_count(), 3);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[0][0], "Servers");
        assert!(t.rows[0][1].contains("High uptime cluster"));
        assert!(t.rows[0][1].contains("with auto failover"));
        assert_eq!(t.rows[0][2], "99.9%");
        assert_eq!(t.rows[1], vec!["Storage", "NVMe array", "4.2 TB"]);
        assert!(t.merges.contains(&TableMergedCell {
            row: 0,
            col: 1,
            rowspan: 1,
            colspan: 2,
        }));
    }
}
