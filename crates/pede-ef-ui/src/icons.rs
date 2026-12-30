use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Select,
    Pan,
    EditText,
    TextBox,
    AddImage,
    VectorSvg,
    AddLink,
    Sign,
    ZoomIn,
    ZoomOut,
    FitPage,
    Undo,
    Redo,
    AlignLeft,
    AlignCenterH,
    AlignRight,
    AlignTop,
    AlignCenterV,
    AlignBottom,
    FlipH,
    FlipV,
    RotateCW,
    RotateCCW,
    Trash,
    PopOut,
    DockBack,
    Portrait,
    Landscape,
    Combine,
    BoxSelect,
    Lasso,
    ShapeRect,
    ShapeRoundedRect,
    ShapeEllipse,
    ShapeTriangle,
    ShapeDiamond,
    ShapePentagon,
    ShapeHexagon,
    ShapeStar,
    ShapeLine,
    ShapeArrow,
    ShapeDoubleArrow,
    QrScan,
    SvgImport,
    Search,
    Replace,
    SplitHorizontal,
    SplitVertical,
    SplitGrid,
    LayoutSingle,
    LayoutVertical,
    LayoutHorizontal,
    LayoutGrid,
    ArrowUp,
    ArrowDown,
    ChevronLeft,
    ChevronRight,
    BringFront,
    SendBack,
    Swap,
    Play,
    Grip,
    Angle,
    Dot,
    Font,
    RawImage,
    Copy,
    Paste,
    Duplicate,
    Print,
    History,
    Clipboard,
    Plus,
    Lock,
    Unlock,
    Palette,
    Layers,
    Ocr,
    Watermark,
    Mcp,
    Ruler,
    RealScale,
    BoxOcr,
    Close,
    Table,
    Formula,
    Keyboard,
    Mods,
    BoxScan,
    Present,
    Fullscreen,
    ExitFullscreen,
    Laser,
    Pen,
    Highlighter,
    Eraser,
    BlackScreen,
    Timer,
    Camera,
}

pub fn draw_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let r = rect.shrink(rect.width().min(rect.height()) * 0.14);
    let c = r.center();
    let w = r.width();
    let h = r.height();
    let sw = (w.min(h) * 0.105).clamp(1.2, 2.0);
    let st = Stroke::new(sw, color);
    let p = |nx: f32, ny: f32| Pos2::new(r.left() + w * nx, r.top() + h * ny);

    match kind {
        IconKind::Select => {
            let pts = vec![
                p(0.22, 0.10),
                p(0.22, 0.84),
                p(0.42, 0.64),
                p(0.62, 0.90),
                p(0.73, 0.83),
                p(0.54, 0.58),
                p(0.80, 0.55),
                p(0.22, 0.10),
            ];
            painter.line(pts, st);
        }
        IconKind::Pan => {
            painter.line_segment([p(0.5, 0.12), p(0.5, 0.88)], st);
            painter.line_segment([p(0.12, 0.5), p(0.88, 0.5)], st);
            painter.line(vec![p(0.36, 0.25), p(0.5, 0.10), p(0.64, 0.25)], st);
            painter.line(vec![p(0.36, 0.75), p(0.5, 0.90), p(0.64, 0.75)], st);
            painter.line(vec![p(0.25, 0.36), p(0.10, 0.5), p(0.25, 0.64)], st);
            painter.line(vec![p(0.75, 0.36), p(0.90, 0.5), p(0.75, 0.64)], st);
        }
        IconKind::EditText => {
            painter.line_segment([p(0.16, 0.20), p(0.68, 0.20)], st);
            painter.line_segment([p(0.42, 0.20), p(0.42, 0.84)], st);
            painter.line_segment([p(0.28, 0.84), p(0.56, 0.84)], st);
            // Caret / I-beam beside text
            painter.line_segment([p(0.82, 0.16), p(0.82, 0.88)], st);
            painter.line_segment([p(0.74, 0.16), p(0.90, 0.16)], st);
            painter.line_segment([p(0.74, 0.88), p(0.90, 0.88)], st);
        }
        IconKind::TextBox => {
            painter.rect_stroke(r.shrink(w * 0.04), CornerRadius::same(2), st, egui::StrokeKind::Inside);
            painter.line_segment([p(0.28, 0.32), p(0.72, 0.32)], st);
            painter.line_segment([p(0.50, 0.32), p(0.50, 0.74)], st);
        }
        IconKind::AddImage => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.08, 0.18), p(0.78, 0.84)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.circle_filled(p(0.30, 0.38), w * 0.065, color);
            painter.line(vec![p(0.12, 0.76), p(0.38, 0.52), p(0.54, 0.68), p(0.66, 0.56), p(0.76, 0.76)], st);
            // Plus badge
            painter.line_segment([p(0.76, 0.18), p(0.96, 0.18)], st);
            painter.line_segment([p(0.86, 0.08), p(0.86, 0.28)], st);
        }
        IconKind::VectorSvg => {
            painter.line(
                vec![p(0.16, 0.78), p(0.30, 0.24), p(0.70, 0.72), p(0.84, 0.22)],
                st,
            );
            let sq = w * 0.11;
            for pt in [p(0.16, 0.78), p(0.84, 0.22)] {
                painter.rect_filled(Rect::from_center_size(pt, Vec2::splat(sq)), CornerRadius::ZERO, color);
            }
        }
        IconKind::AddLink => {
            painter.line(
                vec![p(0.45, 0.35), p(0.64, 0.16), p(0.84, 0.36), p(0.65, 0.55)],
                st,
            );
            painter.line(
                vec![p(0.55, 0.65), p(0.36, 0.84), p(0.16, 0.64), p(0.35, 0.45)],
                st,
            );
            painter.line_segment([p(0.38, 0.62), p(0.62, 0.38)], st);
        }
        IconKind::Sign => {
            // Nib + signature curve
            painter.line(vec![p(0.52, 0.14), p(0.84, 0.14), p(0.64, 0.58), p(0.42, 0.46), p(0.52, 0.14)], st);
            painter.line(vec![p(0.12, 0.80), p(0.30, 0.68), p(0.46, 0.84), p(0.68, 0.72), p(0.88, 0.82)], st);
        }
        IconKind::ZoomIn | IconKind::ZoomOut => {
            let center = p(0.42, 0.42);
            let rad = w * 0.28;
            painter.circle_stroke(center, rad, st);
            painter.line_segment([p(0.62, 0.62), p(0.88, 0.88)], st);
            painter.line_segment(
                [Pos2::new(center.x - rad * 0.45, center.y), Pos2::new(center.x + rad * 0.45, center.y)],
                st,
            );
            if kind == IconKind::ZoomIn {
                painter.line_segment(
                    [Pos2::new(center.x, center.y - rad * 0.45), Pos2::new(center.x, center.y + rad * 0.45)],
                    st,
                );
            }
        }
        IconKind::FitPage => {
            painter.line(vec![p(0.12, 0.34), p(0.12, 0.12), p(0.34, 0.12)], st);
            painter.line(vec![p(0.66, 0.12), p(0.88, 0.12), p(0.88, 0.34)], st);
            painter.line(vec![p(0.88, 0.66), p(0.88, 0.88), p(0.66, 0.88)], st);
            painter.line(vec![p(0.34, 0.88), p(0.12, 0.88), p(0.12, 0.66)], st);
        }
        IconKind::Undo => {
            painter.line(
                vec![p(0.18, 0.36), p(0.64, 0.36), p(0.82, 0.50), p(0.82, 0.74), p(0.56, 0.74)],
                st,
            );
            painter.line(vec![p(0.32, 0.20), p(0.14, 0.36), p(0.32, 0.52)], st);
        }
        IconKind::Redo => {
            painter.line(
                vec![p(0.82, 0.36), p(0.36, 0.36), p(0.18, 0.50), p(0.18, 0.74), p(0.44, 0.74)],
                st,
            );
            painter.line(vec![p(0.68, 0.20), p(0.86, 0.36), p(0.68, 0.52)], st);
        }
        IconKind::AlignLeft => {
            painter.line_segment([p(0.14, 0.12), p(0.14, 0.88)], st);
            painter.rect_filled(Rect::from_min_max(p(0.26, 0.24), p(0.84, 0.44)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(p(0.26, 0.56), p(0.62, 0.76)), CornerRadius::same(1), color);
        }
        IconKind::AlignCenterH => {
            painter.line_segment([p(0.50, 0.10), p(0.50, 0.90)], st);
            painter.rect_filled(Rect::from_min_max(p(0.18, 0.24), p(0.82, 0.44)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(p(0.28, 0.56), p(0.72, 0.76)), CornerRadius::same(1), color);
        }
        IconKind::AlignRight => {
            painter.line_segment([p(0.86, 0.12), p(0.86, 0.88)], st);
            painter.rect_filled(Rect::from_min_max(p(0.16, 0.24), p(0.74, 0.44)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(p(0.38, 0.56), p(0.74, 0.76)), CornerRadius::same(1), color);
        }
        IconKind::AlignTop => {
            painter.line_segment([p(0.12, 0.14), p(0.88, 0.14)], st);
            painter.rect_filled(Rect::from_min_max(p(0.24, 0.26), p(0.44, 0.84)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(p(0.56, 0.26), p(0.76, 0.62)), CornerRadius::same(1), color);
        }
        IconKind::AlignCenterV => {
            painter.line_segment([p(0.10, 0.50), p(0.90, 0.50)], st);
            painter.rect_filled(Rect::from_min_max(p(0.24, 0.18), p(0.44, 0.82)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(p(0.56, 0.28), p(0.76, 0.72)), CornerRadius::same(1), color);
        }
        IconKind::AlignBottom => {
            painter.line_segment([p(0.12, 0.86), p(0.88, 0.86)], st);
            painter.rect_filled(Rect::from_min_max(p(0.24, 0.16), p(0.44, 0.74)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(p(0.56, 0.38), p(0.76, 0.74)), CornerRadius::same(1), color);
        }
        IconKind::FlipH => {
            painter.line_segment([p(0.50, 0.12), p(0.50, 0.88)], st);
            painter.line(vec![p(0.14, 0.26), p(0.14, 0.74), p(0.38, 0.50), p(0.14, 0.26)], st);
            painter.rect_filled(Rect::from_min_max(p(0.64, 0.30), p(0.86, 0.70)), CornerRadius::same(1), color);
        }
        IconKind::FlipV => {
            painter.line_segment([p(0.12, 0.50), p(0.88, 0.50)], st);
            painter.line(vec![p(0.26, 0.14), p(0.74, 0.14), p(0.50, 0.38), p(0.26, 0.14)], st);
            painter.rect_filled(Rect::from_min_max(p(0.30, 0.64), p(0.70, 0.86)), CornerRadius::same(1), color);
        }
        IconKind::RotateCW => {
            painter.line(
                vec![p(0.78, 0.38), p(0.62, 0.18), p(0.34, 0.20), p(0.18, 0.48), p(0.28, 0.76), p(0.58, 0.82), p(0.80, 0.66)],
                st,
            );
            painter.line(vec![p(0.64, 0.38), p(0.82, 0.38), p(0.82, 0.20)], st);
        }
        IconKind::RotateCCW => {
            painter.line(
                vec![p(0.22, 0.38), p(0.38, 0.18), p(0.66, 0.20), p(0.82, 0.48), p(0.72, 0.76), p(0.42, 0.82), p(0.20, 0.66)],
                st,
            );
            painter.line(vec![p(0.36, 0.38), p(0.18, 0.38), p(0.18, 0.20)], st);
        }
        IconKind::Trash => {
            painter.line_segment([p(0.18, 0.26), p(0.82, 0.26)], st);
            painter.line_segment([p(0.38, 0.14), p(0.62, 0.14)], st);
            painter.rect_stroke(
                Rect::from_min_max(p(0.24, 0.26), p(0.76, 0.86)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(0.42, 0.38), p(0.42, 0.74)], st);
            painter.line_segment([p(0.58, 0.38), p(0.58, 0.74)], st);
        }
        IconKind::PopOut => {
            painter.line(
                vec![p(0.50, 0.22), p(0.16, 0.22), p(0.16, 0.84), p(0.78, 0.84), p(0.78, 0.50)],
                st,
            );
            painter.line_segment([p(0.46, 0.54), p(0.86, 0.14)], st);
            painter.line(vec![p(0.62, 0.14), p(0.86, 0.14), p(0.86, 0.38)], st);
        }
        IconKind::DockBack => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.14, 0.14), p(0.86, 0.86)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(0.76, 0.24), p(0.34, 0.66)], st);
            painter.line(vec![p(0.34, 0.42), p(0.34, 0.66), p(0.58, 0.66)], st);
        }
        IconKind::Portrait => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.24, 0.10), p(0.76, 0.90)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::Landscape => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.10, 0.24), p(0.90, 0.76)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::Combine => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.12, 0.14), p(0.58, 0.72)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(0.42, 0.28), p(0.88, 0.86)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
            let _ = c;
        }
        IconKind::BoxSelect => {
            for (a, b) in [
                (p(0.14, 0.14), p(0.36, 0.14)),
                (p(0.64, 0.14), p(0.86, 0.14)),
                (p(0.86, 0.14), p(0.86, 0.36)),
                (p(0.86, 0.64), p(0.86, 0.86)),
                (p(0.64, 0.86), p(0.86, 0.86)),
                (p(0.14, 0.86), p(0.36, 0.86)),
                (p(0.14, 0.14), p(0.14, 0.36)),
                (p(0.14, 0.64), p(0.14, 0.86)),
            ] {
                painter.line_segment([a, b], st);
            }
        }
        IconKind::Lasso => {
            painter.line(
                vec![
                    p(0.24, 0.28),
                    p(0.54, 0.14),
                    p(0.82, 0.34),
                    p(0.76, 0.64),
                    p(0.42, 0.72),
                    p(0.18, 0.56),
                    p(0.24, 0.28),
                ],
                st,
            );
            painter.line_segment([p(0.44, 0.72), p(0.56, 0.90)], st);
        }
        IconKind::ShapeRect => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.14, 0.20), p(0.86, 0.80)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::ShapeRoundedRect => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.14, 0.20), p(0.86, 0.80)),
                CornerRadius::same(4),
                st,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::ShapeEllipse => {
            painter.circle_stroke(c, w * 0.36, st);
        }
        IconKind::ShapeTriangle => {
            painter.line(vec![p(0.50, 0.14), p(0.86, 0.84), p(0.14, 0.84), p(0.50, 0.14)], st);
        }
        IconKind::ShapeDiamond => {
            painter.line(
                vec![p(0.50, 0.12), p(0.88, 0.50), p(0.50, 0.88), p(0.12, 0.50), p(0.50, 0.12)],
                st,
            );
        }
        IconKind::ShapePentagon => {
            let pts: Vec<Pos2> = (0..=5)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + (i % 5) as f32 * std::f32::consts::TAU / 5.0;
                    Pos2::new(c.x + w * 0.38 * a.cos(), c.y + h * 0.38 * a.sin())
                })
                .collect();
            painter.line(pts, st);
        }
        IconKind::ShapeHexagon => {
            let pts: Vec<Pos2> = (0..=6)
                .map(|i| {
                    let a = (i % 6) as f32 * std::f32::consts::TAU / 6.0;
                    Pos2::new(c.x + w * 0.38 * a.cos(), c.y + h * 0.38 * a.sin())
                })
                .collect();
            painter.line(pts, st);
        }
        IconKind::ShapeStar => {
            let pts: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let idx = i % 10;
                    let a = -std::f32::consts::FRAC_PI_2 + idx as f32 * std::f32::consts::TAU / 10.0;
                    let rad = if idx % 2 == 0 { 0.42 } else { 0.18 };
                    Pos2::new(c.x + w * rad * a.cos(), c.y + h * rad * a.sin())
                })
                .collect();
            painter.line(pts, st);
        }
        IconKind::ShapeLine => {
            painter.line_segment([p(0.14, 0.82), p(0.86, 0.18)], st);
        }
        IconKind::ShapeArrow => {
            painter.line_segment([p(0.14, 0.82), p(0.84, 0.16)], st);
            painter.line(vec![p(0.50, 0.16), p(0.84, 0.16), p(0.84, 0.50)], st);
        }
        IconKind::ShapeDoubleArrow => {
            painter.line_segment([p(0.16, 0.84), p(0.84, 0.16)], st);
            painter.line(vec![p(0.54, 0.16), p(0.84, 0.16), p(0.84, 0.46)], st);
            painter.line(vec![p(0.16, 0.54), p(0.16, 0.84), p(0.46, 0.84)], st);
        }
        IconKind::QrScan => {
            painter.rect_stroke(Rect::from_min_max(p(0.14, 0.14), p(0.44, 0.44)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(p(0.56, 0.14), p(0.86, 0.44)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(p(0.14, 0.56), p(0.44, 0.86)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(p(0.24, 0.24), p(0.34, 0.34)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(p(0.66, 0.24), p(0.76, 0.34)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(p(0.24, 0.66), p(0.34, 0.76)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(p(0.56, 0.56), p(0.70, 0.70)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(p(0.74, 0.74), p(0.86, 0.86)), 0.0, color);
        }
        IconKind::SvgImport => {
            painter.line(vec![p(0.16, 0.78), p(0.44, 0.22), p(0.84, 0.64)], st);
            painter.circle_stroke(p(0.44, 0.22), w * 0.09, st);
            painter.line_segment([p(0.18, 0.26), p(0.40, 0.26)], st);
            painter.line_segment([p(0.70, 0.24), p(0.90, 0.24)], st);
            painter.line_segment([p(0.80, 0.14), p(0.80, 0.34)], st);
        }
        IconKind::Search => {
            let ctr = p(0.44, 0.44);
            painter.circle_stroke(ctr, w * 0.27, st);
            painter.line_segment([p(0.63, 0.63), p(0.88, 0.88)], st);
        }
        IconKind::Replace => {
            painter.line(vec![p(0.14, 0.34), p(0.82, 0.34), p(0.66, 0.18)], st);
            painter.line(vec![p(0.86, 0.66), p(0.18, 0.66), p(0.34, 0.82)], st);
        }
        IconKind::SplitHorizontal => {
            painter.rect_stroke(Rect::from_min_max(p(0.12, 0.16), p(0.88, 0.84)), 1.0, st, egui::StrokeKind::Inside);
            painter.line_segment([p(0.50, 0.16), p(0.50, 0.84)], st);
        }
        IconKind::SplitVertical => {
            painter.rect_stroke(Rect::from_min_max(p(0.12, 0.16), p(0.88, 0.84)), 1.0, st, egui::StrokeKind::Inside);
            painter.line_segment([p(0.12, 0.50), p(0.88, 0.50)], st);
        }
        IconKind::SplitGrid | IconKind::LayoutGrid => {
            painter.rect_stroke(Rect::from_min_max(p(0.12, 0.12), p(0.44, 0.44)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(p(0.56, 0.12), p(0.88, 0.44)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(p(0.12, 0.56), p(0.44, 0.88)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(p(0.56, 0.56), p(0.88, 0.88)), 1.0, st, egui::StrokeKind::Inside);
        }
        IconKind::LayoutSingle => {
            painter.rect_stroke(Rect::from_min_max(p(0.22, 0.12), p(0.78, 0.88)), 1.0, st, egui::StrokeKind::Inside);
        }
        IconKind::LayoutVertical => {
            painter.rect_stroke(Rect::from_min_max(p(0.26, 0.10), p(0.74, 0.44)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(p(0.26, 0.56), p(0.74, 0.90)), 1.0, st, egui::StrokeKind::Inside);
        }
        IconKind::LayoutHorizontal => {
            painter.rect_stroke(Rect::from_min_max(p(0.10, 0.24), p(0.44, 0.76)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(p(0.56, 0.24), p(0.90, 0.76)), 1.0, st, egui::StrokeKind::Inside);
        }
        IconKind::ArrowUp => {
            painter.line_segment([p(0.50, 0.86), p(0.50, 0.18)], st);
            painter.line(vec![p(0.24, 0.44), p(0.50, 0.16), p(0.76, 0.44)], st);
        }
        IconKind::ArrowDown => {
            painter.line_segment([p(0.50, 0.14), p(0.50, 0.82)], st);
            painter.line(vec![p(0.24, 0.56), p(0.50, 0.84), p(0.76, 0.56)], st);
        }
        IconKind::ChevronLeft => {
            painter.line(vec![p(0.66, 0.20), p(0.32, 0.50), p(0.66, 0.80)], st);
        }
        IconKind::ChevronRight => {
            painter.line(vec![p(0.34, 0.20), p(0.68, 0.50), p(0.34, 0.80)], st);
        }
        IconKind::BringFront => {
            painter.line_segment([p(0.18, 0.14), p(0.82, 0.14)], st);
            painter.line_segment([p(0.50, 0.88), p(0.50, 0.30)], st);
            painter.line(vec![p(0.28, 0.50), p(0.50, 0.28), p(0.72, 0.50)], st);
        }
        IconKind::SendBack => {
            painter.line_segment([p(0.18, 0.86), p(0.82, 0.86)], st);
            painter.line_segment([p(0.50, 0.12), p(0.50, 0.70)], st);
            painter.line(vec![p(0.28, 0.50), p(0.50, 0.72), p(0.72, 0.50)], st);
        }
        IconKind::Swap => {
            painter.line(vec![p(0.14, 0.36), p(0.84, 0.36), p(0.66, 0.18)], st);
            painter.line(vec![p(0.86, 0.64), p(0.16, 0.64), p(0.34, 0.82)], st);
        }
        IconKind::Play => {
            painter.line(vec![p(0.28, 0.16), p(0.82, 0.50), p(0.28, 0.84), p(0.28, 0.16)], st);
        }
        IconKind::Grip => {
            painter.line_segment([p(0.18, 0.30), p(0.82, 0.30)], st);
            painter.line_segment([p(0.18, 0.50), p(0.82, 0.50)], st);
            painter.line_segment([p(0.18, 0.70), p(0.82, 0.70)], st);
        }
        IconKind::Angle => {
            painter.line(vec![p(0.78, 0.22), p(0.18, 0.82), p(0.84, 0.82)], st);
            painter.line(vec![p(0.46, 0.54), p(0.56, 0.68), p(0.58, 0.82)], st);
        }
        IconKind::Dot => {
            painter.circle_filled(c, w * 0.22, color);
        }
        IconKind::Font => {
            painter.line(vec![p(0.18, 0.84), p(0.50, 0.16), p(0.82, 0.84)], st);
            painter.line_segment([p(0.30, 0.62), p(0.70, 0.62)], st);
        }
        IconKind::RawImage => {
            painter.rect_stroke(Rect::from_min_max(p(0.12, 0.18), p(0.88, 0.84)), 1.0, st, egui::StrokeKind::Inside);
            painter.circle_filled(p(0.32, 0.38), w * 0.07, color);
            painter.line(vec![p(0.16, 0.76), p(0.44, 0.50), p(0.62, 0.66), p(0.84, 0.44)], st);
        }
        IconKind::Copy => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.14, 0.28), p(0.66, 0.88)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line(
                vec![p(0.34, 0.28), p(0.34, 0.12), p(0.86, 0.12), p(0.86, 0.72), p(0.66, 0.72)],
                st,
            );
        }
        IconKind::Paste => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.20, 0.20), p(0.80, 0.88)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(Rect::from_min_max(p(0.36, 0.10), p(0.64, 0.24)), CornerRadius::same(1), color);
        }
        IconKind::Duplicate => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.14, 0.14), p(0.66, 0.66)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(0.34, 0.34), p(0.86, 0.86)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::Print => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.26, 0.12), p(0.74, 0.34)),
                CornerRadius::ZERO,
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(0.12, 0.34), p(0.88, 0.68)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(0.28, 0.56), p(0.72, 0.88)),
                CornerRadius::ZERO,
                st,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::History => {
            painter.circle_stroke(c, w * 0.36, st);
            painter.line(vec![c, p(0.50, 0.28)], st);
            painter.line(vec![c, p(0.70, 0.54)], st);
        }
        IconKind::Clipboard => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.18, 0.20), p(0.82, 0.88)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(Rect::from_min_max(p(0.34, 0.10), p(0.66, 0.26)), CornerRadius::same(2), color);
            painter.line_segment([p(0.32, 0.46), p(0.68, 0.46)], st);
            painter.line_segment([p(0.32, 0.66), p(0.62, 0.66)], st);
        }
        IconKind::Plus => {
            painter.line_segment([p(0.50, 0.16), p(0.50, 0.84)], st);
            painter.line_segment([p(0.16, 0.50), p(0.84, 0.50)], st);
        }
        IconKind::Lock => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.22, 0.44), p(0.78, 0.86)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line(vec![p(0.32, 0.44), p(0.32, 0.22), p(0.68, 0.22), p(0.68, 0.44)], st);
        }
        IconKind::Unlock => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.22, 0.44), p(0.78, 0.86)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line(vec![p(0.32, 0.44), p(0.32, 0.18), p(0.68, 0.18)], st);
        }
        IconKind::Palette => {
            painter.circle_stroke(c, w * 0.38, st);
            painter.circle_filled(p(0.36, 0.38), w * 0.08, color);
            painter.circle_filled(p(0.58, 0.34), w * 0.08, color);
            painter.circle_filled(p(0.62, 0.60), w * 0.08, color);
        }
        IconKind::Layers => {
            painter.line(
                vec![p(0.50, 0.14), p(0.88, 0.32), p(0.50, 0.50), p(0.12, 0.32), p(0.50, 0.14)],
                st,
            );
            painter.line(vec![p(0.12, 0.52), p(0.50, 0.70), p(0.88, 0.52)], st);
            painter.line(vec![p(0.12, 0.72), p(0.50, 0.90), p(0.88, 0.72)], st);
        }
        IconKind::Ocr => {
            painter.line(vec![p(0.16, 0.32), p(0.16, 0.16), p(0.32, 0.16)], st);
            painter.line(vec![p(0.68, 0.16), p(0.84, 0.16), p(0.84, 0.32)], st);
            painter.line(vec![p(0.16, 0.68), p(0.16, 0.84), p(0.32, 0.84)], st);
            painter.line(vec![p(0.68, 0.84), p(0.84, 0.84), p(0.84, 0.68)], st);
            painter.line_segment([p(0.30, 0.38), p(0.70, 0.38)], st);
            painter.line_segment([p(0.50, 0.38), p(0.50, 0.68)], st);
        }
        IconKind::Watermark => {
            painter.rect_stroke(Rect::from_min_max(p(0.16, 0.14), p(0.84, 0.86)), 1.0, st, egui::StrokeKind::Inside);
            painter.line_segment([p(0.24, 0.72), p(0.76, 0.28)], st);
            painter.line_segment([p(0.38, 0.74), p(0.76, 0.42)], st);
        }
        IconKind::Mcp => {
            painter.circle_stroke(p(0.24, 0.50), w * 0.12, st);
            painter.circle_stroke(p(0.74, 0.28), w * 0.12, st);
            painter.circle_stroke(p(0.74, 0.72), w * 0.12, st);
            painter.line_segment([p(0.35, 0.44), p(0.63, 0.32)], st);
            painter.line_segment([p(0.35, 0.56), p(0.63, 0.68)], st);
        }
        IconKind::Ruler => {
            let pts = vec![
                p(0.10, 0.68),
                p(0.68, 0.10),
                p(0.90, 0.32),
                p(0.32, 0.90),
                p(0.10, 0.68),
            ];
            painter.line(pts, st);
            painter.line_segment([p(0.26, 0.52), p(0.36, 0.62)], st);
            painter.line_segment([p(0.40, 0.38), p(0.54, 0.52)], st);
            painter.line_segment([p(0.54, 0.24), p(0.64, 0.34)], st);
        }
        IconKind::RealScale => {
            painter.rect_stroke(Rect::from_min_max(p(0.12, 0.22), p(0.88, 0.78)), 1.5, st, egui::StrokeKind::Inside);
            painter.line_segment([p(0.28, 0.36), p(0.28, 0.64)], st);
            painter.line_segment([p(0.50, 0.42), p(0.50, 0.45)], st);
            painter.line_segment([p(0.50, 0.56), p(0.50, 0.59)], st);
            painter.line_segment([p(0.72, 0.36), p(0.72, 0.64)], st);
        }
        IconKind::BoxOcr => {
            // Dashed viewfinder brackets + inner text lines
            painter.line(vec![p(0.12, 0.34), p(0.12, 0.12), p(0.34, 0.12)], st);
            painter.line(vec![p(0.66, 0.12), p(0.88, 0.12), p(0.88, 0.34)], st);
            painter.line(vec![p(0.88, 0.66), p(0.88, 0.88), p(0.66, 0.88)], st);
            painter.line(vec![p(0.34, 0.88), p(0.12, 0.88), p(0.12, 0.66)], st);
            painter.line_segment([p(0.28, 0.40), p(0.72, 0.40)], st);
            painter.line_segment([p(0.28, 0.58), p(0.62, 0.58)], st);
        }
        IconKind::Close => {
            painter.line_segment([p(0.22, 0.22), p(0.78, 0.78)], st);
            painter.line_segment([p(0.78, 0.22), p(0.22, 0.78)], st);
        }
        IconKind::Table => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.12, 0.16), p(0.88, 0.84)),
                CornerRadius::same(1),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(0.12, 0.38), p(0.88, 0.38)], st);
            painter.line_segment([p(0.12, 0.62), p(0.88, 0.62)], st);
            painter.line_segment([p(0.42, 0.16), p(0.42, 0.84)], st);
            painter.line_segment([p(0.68, 0.16), p(0.68, 0.84)], st);
        }
        IconKind::Formula => {
            // Geometric sigma symbol
            let pts = vec![
                p(0.78, 0.26),
                p(0.78, 0.16),
                p(0.22, 0.16),
                p(0.56, 0.50),
                p(0.22, 0.84),
                p(0.78, 0.84),
                p(0.78, 0.72),
            ];
            painter.line(pts, st);
        }
        IconKind::Keyboard => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.08, 0.24), p(0.92, 0.78)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            for nx in [0.22, 0.38, 0.54, 0.70] {
                painter.rect_filled(
                    Rect::from_center_size(p(nx, 0.40), Vec2::splat(w * 0.08)),
                    CornerRadius::ZERO,
                    color,
                );
            }
            painter.line_segment([p(0.28, 0.62), p(0.72, 0.62)], st);
        }
        IconKind::Mods => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.16, 0.30), p(0.76, 0.86)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_min_max(p(0.36, 0.12), p(0.58, 0.30)),
                CornerRadius::same(1),
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(p(0.76, 0.48), p(0.92, 0.68)),
                CornerRadius::same(1),
                color,
            );
        }
        IconKind::BoxScan => {
            painter.line(vec![p(0.10, 0.32), p(0.10, 0.10), p(0.32, 0.10)], st);
            painter.line(vec![p(0.68, 0.10), p(0.90, 0.10), p(0.90, 0.32)], st);
            painter.line(vec![p(0.90, 0.68), p(0.90, 0.90), p(0.68, 0.90)], st);
            painter.line(vec![p(0.32, 0.90), p(0.10, 0.90), p(0.10, 0.68)], st);
            painter.line_segment([p(0.26, 0.34), p(0.26, 0.66)], st);
            painter.line_segment([p(0.42, 0.34), p(0.42, 0.66)], st);
            painter.line_segment([p(0.56, 0.34), p(0.56, 0.66)], st);
            painter.line_segment([p(0.74, 0.34), p(0.74, 0.66)], st);
        }
        IconKind::Present => {
            // Projection screen with play triangle and tripod stand
            painter.rect_stroke(
                Rect::from_min_max(p(0.08, 0.14), p(0.92, 0.68)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(0.04, 0.14), p(0.96, 0.14)], st);
            painter.line_segment([p(0.50, 0.68), p(0.50, 0.88)], st);
            painter.line_segment([p(0.50, 0.72), p(0.28, 0.90)], st);
            painter.line_segment([p(0.50, 0.72), p(0.72, 0.90)], st);
            painter.add(egui::Shape::convex_polygon(
                vec![p(0.42, 0.28), p(0.42, 0.54), p(0.65, 0.41)],
                color,
                Stroke::NONE,
            ));
        }
        IconKind::Fullscreen => {
            // Four outward corner arrows
            painter.line(vec![p(0.12, 0.36), p(0.12, 0.12), p(0.36, 0.12)], st);
            painter.line(vec![p(0.64, 0.12), p(0.88, 0.12), p(0.88, 0.36)], st);
            painter.line(vec![p(0.88, 0.64), p(0.88, 0.88), p(0.64, 0.88)], st);
            painter.line(vec![p(0.36, 0.88), p(0.12, 0.88), p(0.12, 0.64)], st);
            painter.line_segment([p(0.13, 0.13), p(0.34, 0.34)], st);
            painter.line_segment([p(0.87, 0.13), p(0.66, 0.34)], st);
            painter.line_segment([p(0.87, 0.87), p(0.66, 0.66)], st);
            painter.line_segment([p(0.13, 0.87), p(0.34, 0.66)], st);
        }
        IconKind::ExitFullscreen => {
            // Four inward corner brackets
            painter.line(vec![p(0.12, 0.34), p(0.34, 0.34), p(0.34, 0.12)], st);
            painter.line(vec![p(0.66, 0.12), p(0.66, 0.34), p(0.88, 0.34)], st);
            painter.line(vec![p(0.88, 0.66), p(0.66, 0.66), p(0.66, 0.88)], st);
            painter.line(vec![p(0.34, 0.88), p(0.34, 0.66), p(0.12, 0.66)], st);
        }
        IconKind::Laser => {
            // Center glowing dot with 4 short radial rays
            painter.circle_filled(c, w.min(h) * 0.14, color);
            painter.circle_stroke(c, w.min(h) * 0.25, Stroke::new(sw * 0.75, color));
            painter.line_segment([p(0.50, 0.08), p(0.50, 0.21)], st);
            painter.line_segment([p(0.50, 0.79), p(0.50, 0.92)], st);
            painter.line_segment([p(0.08, 0.50), p(0.21, 0.50)], st);
            painter.line_segment([p(0.79, 0.50), p(0.92, 0.50)], st);
        }
        IconKind::Pen => {
            // Angled stylus / pen body with nib
            painter.line(
                vec![
                    p(0.18, 0.82),
                    p(0.24, 0.60),
                    p(0.70, 0.14),
                    p(0.86, 0.30),
                    p(0.40, 0.76),
                    p(0.18, 0.82),
                ],
                st,
            );
            painter.line_segment([p(0.60, 0.24), p(0.76, 0.40)], st);
        }
        IconKind::Highlighter => {
            // Wide chisel marker + highlight strip underneath
            painter.line(
                vec![
                    p(0.26, 0.66),
                    p(0.68, 0.18),
                    p(0.86, 0.34),
                    p(0.44, 0.82),
                    p(0.26, 0.66),
                ],
                st,
            );
            painter.line_segment([p(0.14, 0.84), p(0.40, 0.84)], Stroke::new(sw * 1.4, color));
            painter.line_segment([p(0.48, 0.84), p(0.86, 0.84)], Stroke::new(sw * 0.9, color));
        }
        IconKind::Eraser => {
            // Angled eraser block with divider band and baseline
            painter.line(
                vec![
                    p(0.18, 0.62),
                    p(0.54, 0.20),
                    p(0.84, 0.46),
                    p(0.52, 0.84),
                    p(0.32, 0.84),
                    p(0.18, 0.62),
                ],
                st,
            );
            painter.line_segment([p(0.36, 0.42), p(0.66, 0.68)], st);
            painter.line_segment([p(0.14, 0.84), p(0.88, 0.84)], st);
        }
        IconKind::BlackScreen => {
            // Darkened monitor frame with diagonal slash
            painter.rect_stroke(
                Rect::from_min_max(p(0.10, 0.18), p(0.90, 0.72)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_min_max(p(0.16, 0.24), p(0.84, 0.66)),
                CornerRadius::same(1),
                color.linear_multiply(0.35),
            );
            painter.line_segment([p(0.14, 0.14), p(0.86, 0.76)], st);
            painter.line_segment([p(0.36, 0.84), p(0.64, 0.84)], st);
            painter.line_segment([p(0.50, 0.72), p(0.50, 0.84)], st);
        }
        IconKind::Timer => {
            // Minimal stopwatch circle with crown and two hands
            let center = p(0.50, 0.54);
            let rad = w.min(h) * 0.34;
            painter.circle_stroke(center, rad, st);
            painter.line_segment([p(0.40, 0.12), p(0.60, 0.12)], st);
            painter.line_segment([p(0.50, 0.12), p(0.50, 0.20)], st);
            painter.line_segment([center, Pos2::new(center.x, center.y - rad * 0.58)], st);
            painter.line_segment(
                [center, Pos2::new(center.x + rad * 0.45, center.y + rad * 0.16)],
                st,
            );
        }
        IconKind::Camera => {
            let body = Rect::from_min_max(p(0.10, 0.28), p(0.90, 0.84));
            painter.rect_stroke(body, CornerRadius::same(2), st, egui::StrokeKind::Inside);
            let hump = vec![p(0.32, 0.28), p(0.39, 0.16), p(0.61, 0.16), p(0.68, 0.28)];
            painter.line(hump, st);
            painter.circle_stroke(p(0.50, 0.56), w.min(h) * 0.17, st);
            painter.circle_filled(p(0.77, 0.39), (sw * 0.8).max(1.3), color);
        }
    }
}

pub fn icon_button(
    ui: &mut egui::Ui,
    kind: IconKind,
    size: f32,
    active: bool,
    accent: Color32,
    tooltip: &str,
) -> egui::Response {
    let is_danger = matches!(kind, IconKind::Trash | IconKind::Close);
    let danger_col = ui.visuals().error_fg_color;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&resp, active);
        let fill = if is_danger && resp.hovered() {
            danger_col.linear_multiply(0.24)
        } else if active {
            accent.linear_multiply(0.26)
        } else if resp.hovered() {
            visuals.bg_fill
        } else {
            Color32::TRANSPARENT
        };
        let border = if is_danger && resp.hovered() {
            Stroke::new(1.2, danger_col)
        } else if active {
            Stroke::new(1.0, accent)
        } else if resp.hovered() {
            Stroke::new(1.0, visuals.bg_stroke.color)
        } else {
            Stroke::NONE
        };
        ui.painter()
            .rect(rect, CornerRadius::same(4), fill, border, egui::StrokeKind::Inside);
        let fg = if is_danger && resp.hovered() {
            danger_col
        } else if active {
            accent
        } else {
            ui.visuals().text_color()
        };
        draw_icon(ui.painter(), rect, kind, fg);
    }
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

pub fn tool_button(
    ui: &mut egui::Ui,
    kind: IconKind,
    label: &str,
    active: bool,
    accent: Color32,
    tooltip: &str,
) -> egui::Response {
    let icon_sz = 14.0;
    let font_id = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id, ui.visuals().text_color());
    let pad_x = 8.0;
    let total_w = pad_x * 2.0 + icon_sz + 5.0 + galley.size().x;
    let h = ui.spacing().interact_size.y.max(24.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&resp, active);
        let fill = if active {
            accent.linear_multiply(0.25)
        } else if resp.hovered() {
            visuals.bg_fill
        } else {
            visuals.weak_bg_fill
        };
        let stroke = if active {
            Stroke::new(1.0, accent)
        } else {
            visuals.bg_stroke
        };
        ui.painter()
            .rect(rect, CornerRadius::same(4), fill, stroke, egui::StrokeKind::Inside);
        let fg = if active { accent } else { visuals.fg_stroke.color };
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + pad_x + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        draw_icon(ui.painter(), icon_rect, kind, fg);
        let text_pos = Pos2::new(
            icon_rect.right() + 5.0,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
    resp.on_hover_text(tooltip)
}

pub fn small_icon_button(
    ui: &mut egui::Ui,
    kind: IconKind,
    label: &str,
    active: bool,
    accent: Color32,
    tooltip: &str,
) -> egui::Response {
    let is_danger = matches!(kind, IconKind::Trash | IconKind::Close);
    let danger_col = ui.visuals().error_fg_color;
    let icon_sz = 12.0;
    let font_id = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id, ui.visuals().text_color());
    let pad_x = 6.0;
    let gap = if label.is_empty() { 0.0 } else { 4.0 };
    let total_w = pad_x * 2.0 + icon_sz + gap + galley.size().x;
    let h = 21.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&resp, active);
        let fill = if is_danger && resp.hovered() {
            danger_col.linear_multiply(0.24)
        } else if active {
            accent.linear_multiply(0.24)
        } else if resp.hovered() {
            visuals.bg_fill
        } else {
            visuals.weak_bg_fill
        };
        let stroke = if is_danger && resp.hovered() {
            Stroke::new(1.1, danger_col)
        } else if active {
            Stroke::new(1.0, accent)
        } else {
            visuals.bg_stroke
        };
        ui.painter()
            .rect(rect, CornerRadius::same(3), fill, stroke, egui::StrokeKind::Inside);
        let fg = if is_danger && resp.hovered() {
            danger_col
        } else if active {
            accent
        } else {
            visuals.fg_stroke.color
        };
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + pad_x + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        draw_icon(ui.painter(), icon_rect, kind, fg);
        if !label.is_empty() {
            let text_pos = Pos2::new(
                icon_rect.right() + gap,
                rect.center().y - galley.size().y * 0.5,
            );
            ui.painter().galley(text_pos, galley, fg);
        }
    }
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

pub fn danger_icon_button(
    ui: &mut egui::Ui,
    kind: IconKind,
    size: f32,
    tooltip: &str,
) -> egui::Response {
    let danger_col = ui.visuals().error_fg_color;
    icon_button(ui, kind, size, false, danger_col, tooltip)
}
