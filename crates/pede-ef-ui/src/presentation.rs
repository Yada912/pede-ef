use crate::branding::show_small_logotype;
use crate::icons::{small_icon_button, IconKind};
use crate::state::AppState;
use crate::theme::to_color32;
use crate::widgets::draw_drop_overlay;
use eframe::egui;
use pede_ef_core::ops::links::{list_page_links, LinkTarget, PdfLinkInfo};
use pede_ef_core::ops::page_dimensions_pt;
use pede_ef_render::{RenderJob, TileCacheKey};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TRANSITION_DURATION_SECS: f32 = 0.18;
const LASER_TRAIL_SECS: f64 = 0.35;
const HUD_AUTO_HIDE_SECS: f64 = 2.5;
const WHEEL_NAV_COOLDOWN_SECS: f64 = 0.14;
const JUMP_BUFFER_TIMEOUT_SECS: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PresentationBackdrop {
    #[default]
    Black,
    DarkSlate,
    White,
}

impl PresentationBackdrop {
    pub const ALL: [Self; 3] = [Self::Black, Self::DarkSlate, Self::White];

    pub fn label(self) -> &'static str {
        match self {
            PresentationBackdrop::Black => "Black",
            PresentationBackdrop::DarkSlate => "Dark Slate",
            PresentationBackdrop::White => "White",
        }
    }

    pub fn color(self) -> egui::Color32 {
        match self {
            PresentationBackdrop::Black => egui::Color32::from_rgb(0, 0, 0),
            PresentationBackdrop::DarkSlate => egui::Color32::from_rgb(18, 22, 30),
            PresentationBackdrop::White => egui::Color32::from_rgb(245, 246, 248),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SlideTransition {
    None,
    #[default]
    Fade,
    Slide,
}

impl SlideTransition {
    pub const ALL: [Self; 3] = [Self::None, Self::Fade, Self::Slide];

    pub fn label(self) -> &'static str {
        match self {
            SlideTransition::None => "None",
            SlideTransition::Fade => "Fade",
            SlideTransition::Slide => "Slide",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresenterTool {
    #[default]
    Pointer,
    Laser,
    Pen,
    Highlighter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenBlank {
    #[default]
    None,
    Black,
    White,
}

#[derive(Debug, Clone)]
pub struct PresenterStroke {
    pub is_highlighter: bool,
    pub color: [u8; 4],
    pub width_norm: f32,
    pub points: Vec<(f32, f32)>,
}

pub struct PresentationState {
    pub active: bool,
    pub was_fullscreen_before: bool,
    pub tool: PresenterTool,
    pub backdrop: PresentationBackdrop,
    pub transition: SlideTransition,
    pub blank: ScreenBlank,
    pub show_grid: bool,
    pub show_progress_bar: bool,
    pub show_hud_settings: bool,
    pub zoom_multiplier: f32,
    pub pan_offset: egui::Vec2,
    pub pen_color: [u8; 4],
    pub highlighter_color: [u8; 4],
    pub annotations: HashMap<usize, Vec<PresenterStroke>>,
    pub active_stroke: Option<PresenterStroke>,
    pub laser_trail: Vec<(egui::Pos2, f64)>,
    pub last_pointer_move_time: f64,
    pub last_pointer_pos: Option<egui::Pos2>,
    pub last_wheel_nav_time: f64,
    pub timer_started_at: Option<Instant>,
    pub timer_accumulated_secs: f64,
    pub timer_paused: bool,
    pub auto_advance_enabled: bool,
    pub auto_advance_secs: f32,
    pub loop_slides: bool,
    pub last_slide_change_at: Option<Instant>,
    pub transition_from_page: Option<usize>,
    pub transition_from_tex: Option<egui::TextureHandle>,
    pub transition_dir: i8,
    pub transition_started_at: Option<Instant>,
    pub jump_buffer: String,
    pub jump_buffer_updated_at: Option<Instant>,
    pub cached_links_page: Option<(u64, usize)>,
    pub cached_links: Vec<PdfLinkInfo>,
}

impl Default for PresentationState {
    fn default() -> Self {
        Self {
            active: false,
            was_fullscreen_before: false,
            tool: PresenterTool::Pointer,
            backdrop: PresentationBackdrop::Black,
            transition: SlideTransition::Fade,
            blank: ScreenBlank::None,
            show_grid: false,
            show_progress_bar: true,
            show_hud_settings: false,
            zoom_multiplier: 1.0,
            pan_offset: egui::Vec2::ZERO,
            pen_color: [239, 68, 68, 255],
            highlighter_color: [250, 204, 21, 115],
            annotations: HashMap::new(),
            active_stroke: None,
            laser_trail: Vec::new(),
            last_pointer_move_time: 0.0,
            last_pointer_pos: None,
            last_wheel_nav_time: -10.0,
            timer_started_at: None,
            timer_accumulated_secs: 0.0,
            timer_paused: false,
            auto_advance_enabled: false,
            auto_advance_secs: 5.0,
            loop_slides: false,
            last_slide_change_at: None,
            transition_from_page: None,
            transition_from_tex: None,
            transition_dir: 1,
            transition_started_at: None,
            jump_buffer: String::new(),
            jump_buffer_updated_at: None,
            cached_links_page: None,
            cached_links: Vec::new(),
        }
    }
}

impl PresentationState {
    pub fn enter(&mut self, current_fullscreen: bool) {
        self.active = true;
        self.was_fullscreen_before = current_fullscreen;
        self.tool = PresenterTool::Pointer;
        self.blank = ScreenBlank::None;
        self.show_grid = false;
        self.show_hud_settings = false;
        self.zoom_multiplier = 1.0;
        self.pan_offset = egui::Vec2::ZERO;
        self.active_stroke = None;
        self.laser_trail.clear();
        self.jump_buffer.clear();
        self.jump_buffer_updated_at = None;
        self.transition_from_page = None;
        self.transition_from_tex = None;
        self.transition_started_at = None;
        self.timer_accumulated_secs = 0.0;
        self.timer_paused = false;
        let now = Instant::now();
        self.timer_started_at = Some(now);
        self.last_slide_change_at = Some(now);
    }

    /// Leaves presentation mode and returns the pre-presentation fullscreen flag to restore.
    pub fn exit(&mut self) -> bool {
        self.active = false;
        self.show_grid = false;
        self.blank = ScreenBlank::None;
        self.show_hud_settings = false;
        self.active_stroke = None;
        self.laser_trail.clear();
        self.jump_buffer.clear();
        self.jump_buffer_updated_at = None;
        self.transition_from_tex = None;
        self.transition_started_at = None;
        self.timer_started_at = None;
        self.was_fullscreen_before
    }

    pub fn elapsed_secs(&self) -> f64 {
        let mut total = self.timer_accumulated_secs;
        if !self.timer_paused {
            if let Some(start) = self.timer_started_at {
                total += start.elapsed().as_secs_f64();
            }
        }
        total.max(0.0)
    }

    pub fn reset_timer(&mut self) {
        self.timer_accumulated_secs = 0.0;
        if self.timer_paused {
            self.timer_started_at = None;
        } else {
            self.timer_started_at = Some(Instant::now());
        }
    }

    pub fn toggle_timer_pause(&mut self) {
        if self.timer_paused {
            self.timer_paused = false;
            self.timer_started_at = Some(Instant::now());
        } else {
            if let Some(start) = self.timer_started_at.take() {
                self.timer_accumulated_secs += start.elapsed().as_secs_f64();
            }
            self.timer_paused = true;
        }
    }

    pub fn push_jump_digit(&mut self, digit: char) {
        if digit.is_ascii_digit() && self.jump_buffer.len() < 5 {
            self.jump_buffer.push(digit);
            self.jump_buffer_updated_at = Some(Instant::now());
        }
    }

    pub fn commit_jump_buffer(&mut self, page_count: usize) -> Option<usize> {
        let raw = std::mem::take(&mut self.jump_buffer);
        self.jump_buffer_updated_at = None;
        if raw.is_empty() || page_count == 0 {
            return None;
        }
        let parsed = raw.parse::<usize>().ok()?;
        let zero_based = parsed.saturating_sub(1).min(page_count - 1);
        Some(zero_based)
    }

    pub fn undo_stroke(&mut self, page: usize) {
        if let Some(list) = self.annotations.get_mut(&page) {
            list.pop();
        }
    }

    pub fn clear_page_strokes(&mut self, page: usize) {
        self.annotations.remove(&page);
        self.active_stroke = None;
    }

    pub fn clear_all_annotations(&mut self) {
        self.annotations.clear();
        self.active_stroke = None;
    }
}

pub fn step_slide_index(current: usize, delta: isize, page_count: usize, loop_slides: bool) -> usize {
    if page_count == 0 {
        return 0;
    }
    let last = page_count - 1;
    let cur = current.min(last);
    if delta == 0 {
        return cur;
    }
    let raw = cur as isize + delta;
    if loop_slides {
        let pc = page_count as isize;
        raw.rem_euclid(pc) as usize
    } else {
        raw.clamp(0, last as isize) as usize
    }
}

pub fn compute_slide_fit_rect(
    viewport: egui::Rect,
    page_w_pt: f64,
    page_h_pt: f64,
    zoom_mult: f32,
    pan: egui::Vec2,
) -> egui::Rect {
    let pw = (page_w_pt.max(1.0)) as f32;
    let ph = (page_h_pt.max(1.0)) as f32;
    let vw = viewport.width().max(1.0);
    let vh = viewport.height().max(1.0);
    let fit_scale = (vw / pw).min(vh / ph);
    let scale = fit_scale * zoom_mult.clamp(0.5, 6.0);
    let size = egui::vec2(pw * scale, ph * scale);
    egui::Rect::from_center_size(viewport.center() + pan, size)
}

/// Computes a HiDPI-crisp render zoom factor rounded to the nearest 5% bucket so
/// `HybridRenderer::render_page_bytes` renders crisp slides without thrashing the cache.
pub fn compute_presentation_render_zoom(
    slide_rect_logical: egui::Rect,
    page_w_pt: f64,
    page_h_pt: f64,
    pixels_per_point: f32,
) -> (f32, u32) {
    let pw_pt = page_w_pt.max(1.0) as f32;
    let ph_pt = page_h_pt.max(1.0) as f32;
    let base_w_px = pw_pt * (96.0 / 72.0);
    let base_h_px = ph_pt * (96.0 / 72.0);
    let ppp = pixels_per_point.clamp(0.5, 4.0);
    let target_w_px = slide_rect_logical.width().max(1.0) * ppp;
    let target_h_px = slide_rect_logical.height().max(1.0) * ppp;
    let raw_zoom = (target_w_px / base_w_px).max(target_h_px / base_h_px);
    let rounded_pct = (((raw_zoom * 100.0) / 5.0).round() * 5.0).clamp(50.0, 600.0) as u32;
    (rounded_pct as f32 / 100.0, rounded_pct)
}

fn format_elapsed(secs: f64) -> String {
    let total = secs.floor().max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn lookup_page_dims_pt(state: &AppState, page_index: usize) -> (f64, f64) {
    state
        .rendered_page_dimensions
        .get(&page_index)
        .copied()
        .or_else(|| {
            state
                .handle
                .as_ref()
                .and_then(|h| h.doc())
                .and_then(|d| page_dimensions_pt(d, page_index).ok())
        })
        .unwrap_or((792.0, 612.0))
}

fn best_available_page_texture(
    state: &AppState,
    page: usize,
    desired_zoom_pct: u32,
) -> (Option<egui::TextureHandle>, bool) {
    if let Some(exact) = state.textures.get(&(state.doc_revision, page, desired_zoom_pct)) {
        return (Some(exact.clone()), true);
    }
    let mut best: Option<(u32, egui::TextureHandle)> = None;
    for (&(rev, p, z), tex) in &state.textures {
        if rev == state.doc_revision && p == page {
            let diff = z.abs_diff(desired_zoom_pct);
            if best.as_ref().is_none_or(|(bd, _)| diff < *bd) {
                best = Some((diff, tex.clone()));
            }
        }
    }
    if let Some((_, tex)) = best {
        return (Some(tex), false);
    }
    if let Some((lp, tex)) = &state.last_page_texture {
        if *lp == page {
            return (Some(tex.clone()), false);
        }
    }
    if let Some(thumb) = state.thumb_textures.get(&(state.page_revision(page), page)) {
        return (Some(thumb.clone()), false);
    }
    (None, false)
}

fn navigate_to_slide(state: &mut AppState, target_page: usize, desired_zoom_pct: u32) {
    let count = state.page_count();
    if count == 0 {
        return;
    }
    let clamped = target_page.min(count - 1);
    let current = state.active_page;
    if clamped == current {
        return;
    }
    let (prev_tex, _) = best_available_page_texture(state, current, desired_zoom_pct);
    state.presentation.transition_from_page = Some(current);
    state.presentation.transition_from_tex = prev_tex;
    state.presentation.transition_dir = if clamped > current { 1 } else { -1 };
    state.presentation.transition_started_at = Some(Instant::now());
    state.presentation.last_slide_change_at = Some(Instant::now());
    state.presentation.zoom_multiplier = 1.0;
    state.presentation.pan_offset = egui::Vec2::ZERO;
    state.presentation.active_stroke = None;
    state.set_active_page_fast_presentation(clamped);
}

fn ensure_links_cached(state: &mut AppState, page: usize) {
    let key = (state.doc_revision, page);
    if state.presentation.cached_links_page == Some(key) {
        return;
    }
    let links = state
        .handle
        .as_ref()
        .and_then(|h| h.doc())
        .and_then(|d| list_page_links(d, page).ok())
        .unwrap_or_default();
    state.presentation.cached_links = links;
    state.presentation.cached_links_page = Some(key);
}

fn pdf_link_to_screen_rect(
    link: &PdfLinkInfo,
    slide_rect: egui::Rect,
    page_w_pt: f64,
    page_h_pt: f64,
) -> egui::Rect {
    let [x0, y0, x1, y1] = link.rect;
    let pw = page_w_pt.max(1.0) as f32;
    let ph = page_h_pt.max(1.0) as f32;
    let sx0 = slide_rect.left() + (x0.min(x1) as f32 / pw) * slide_rect.width();
    let sx1 = slide_rect.left() + (x0.max(x1) as f32 / pw) * slide_rect.width();
    let sy0 = slide_rect.top() + ((ph - y0.max(y1) as f32) / ph) * slide_rect.height();
    let sy1 = slide_rect.top() + ((ph - y0.min(y1) as f32) / ph) * slide_rect.height();
    egui::Rect::from_min_max(egui::pos2(sx0, sy0), egui::pos2(sx1, sy1))
}

fn draw_strokes(painter: &egui::Painter, slide_rect: egui::Rect, strokes: &[PresenterStroke]) {
    let ref_dim = slide_rect.width().min(slide_rect.height()).max(1.0);
    // Draw highlighters first so crisp pen ink always stays legible above them.
    for pass_highlighter in [true, false] {
        for st in strokes {
            if st.is_highlighter != pass_highlighter || st.points.is_empty() {
                continue;
            }
            let col = egui::Color32::from_rgba_unmultiplied(
                st.color[0],
                st.color[1],
                st.color[2],
                st.color[3],
            );
            let width = (st.width_norm * ref_dim).clamp(1.5, 48.0);
            let screen_pts: Vec<egui::Pos2> = st
                .points
                .iter()
                .map(|&(nx, ny)| {
                    egui::pos2(
                        slide_rect.left() + nx * slide_rect.width(),
                        slide_rect.top() + ny * slide_rect.height(),
                    )
                })
                .collect();
            if screen_pts.len() == 1 {
                painter.circle_filled(screen_pts[0], width * 0.5, col);
            } else {
                painter.add(egui::Shape::line(screen_pts, egui::Stroke::new(width, col)));
            }
        }
    }
}

fn submit_page_render_job(state: &AppState, page: usize, zoom: f32, zoom_pct: u32) {
    if let Some(bytes) = &state.cached_pdf_bytes {
        state.render_worker.submit(RenderJob {
            key: TileCacheKey {
                doc_revision: state.doc_revision,
                page_index: page,
                zoom_pct,
                tile_rect: None,
            },
            is_thumbnail: false,
            pdf_bytes: Arc::clone(bytes),
            zoom,
        });
    }
}

pub fn show_presentation_view(ui: &mut egui::Ui, state: &mut AppState) {
    let ctx = ui.ctx().clone();
    let backdrop_col = state.presentation.backdrop.color();
    let accent = to_color32(&state.theme.active.colors.accent);
    let now_time = ctx.input(|i| i.time);

    // Track pointer motion for HUD auto-hide & laser trail
    let pointer_pos = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()));
    if let Some(pos) = pointer_pos {
        let moved = state
            .presentation
            .last_pointer_pos
            .is_none_or(|prev| prev.distance_sq(pos) > 1.5);
        if moved {
            state.presentation.last_pointer_move_time = now_time;
            state.presentation.last_pointer_pos = Some(pos);
            if state.presentation.tool == PresenterTool::Laser {
                state.presentation.laser_trail.push((pos, now_time));
            }
        }
    }
    state
        .presentation
        .laser_trail
        .retain(|&(_, t)| now_time - t <= LASER_TRAIL_SECS);

    // Expire jump buffer after timeout
    if let Some(updated) = state.presentation.jump_buffer_updated_at {
        if updated.elapsed().as_secs_f64() > JUMP_BUFFER_TIMEOUT_SECS {
            state.presentation.jump_buffer.clear();
            state.presentation.jump_buffer_updated_at = None;
        }
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(backdrop_col))
        .show(ui, |ui| {
            let viewport = ui.max_rect();

            if state.handle.is_none() {
                show_empty_presentation_lobby(ui, state, viewport, accent);
                return;
            }

            let page_count = state.page_count().max(1);
            let active_page = state.active_page.min(page_count - 1);
            let (pw_pt, ph_pt) = lookup_page_dims_pt(state, active_page);
            let slide_rect = compute_slide_fit_rect(
                viewport,
                pw_pt,
                ph_pt,
                state.presentation.zoom_multiplier,
                state.presentation.pan_offset,
            );
            let (_, zoom_pct) = compute_presentation_render_zoom(
                slide_rect,
                pw_pt,
                ph_pt,
                ctx.pixels_per_point(),
            );

            // Handle presentation keyboard shortcuts
            if handle_presentation_keyboard(&ctx, state, page_count, zoom_pct) {
                return;
            }

            // Handle auto-advance timer
            if state.presentation.auto_advance_enabled
                && !state.presentation.show_grid
                && state.presentation.blank == ScreenBlank::None
                && page_count > 1
            {
                let interval = Duration::from_secs_f32(state.presentation.auto_advance_secs.max(1.0));
                if let Some(last_chg) = state.presentation.last_slide_change_at {
                    if last_chg.elapsed() >= interval {
                        let next = step_slide_index(
                            state.active_page,
                            1,
                            page_count,
                            state.presentation.loop_slides,
                        );
                        if next != state.active_page {
                            navigate_to_slide(state, next, zoom_pct);
                        } else if !state.presentation.loop_slides {
                            state.presentation.auto_advance_enabled = false;
                        }
                    }
                } else {
                    state.presentation.last_slide_change_at = Some(Instant::now());
                }
            }

            let active_page = state.active_page.min(page_count - 1);
            let (pw_pt, ph_pt) = lookup_page_dims_pt(state, active_page);
            let slide_rect = compute_slide_fit_rect(
                viewport,
                pw_pt,
                ph_pt,
                state.presentation.zoom_multiplier,
                state.presentation.pan_offset,
            );
            let (render_zoom, zoom_pct) = compute_presentation_render_zoom(
                slide_rect,
                pw_pt,
                ph_pt,
                ctx.pixels_per_point(),
            );

            let (curr_tex, is_exact) = best_available_page_texture(state, active_page, zoom_pct);
            if !is_exact {
                submit_page_render_job(state, active_page, render_zoom, zoom_pct);
            } else {
                // Pre-warm neighboring slides at the presentation zoom level
                if active_page + 1 < page_count
                    && !state
                        .textures
                        .contains_key(&(state.doc_revision, active_page + 1, zoom_pct))
                {
                    submit_page_render_job(state, active_page + 1, render_zoom, zoom_pct);
                } else if active_page > 0
                    && !state
                        .textures
                        .contains_key(&(state.doc_revision, active_page - 1, zoom_pct))
                {
                    submit_page_render_job(state, active_page - 1, render_zoom, zoom_pct);
                }
            }

            ensure_links_cached(state, active_page);

            // Compute HUD visibility before stage click handling
            let near_bottom = pointer_pos.is_some_and(|p| p.y >= viewport.bottom() - 84.0);
            let recent_move = now_time - state.presentation.last_pointer_move_time <= HUD_AUTO_HIDE_SECS;
            let show_hud = state.presentation.show_grid
                || state.presentation.show_hud_settings
                || near_bottom
                || recent_move;
            let hud_rect = egui::Rect::from_center_size(
                egui::pos2(viewport.center().x, viewport.bottom() - 34.0),
                egui::vec2((viewport.width() - 32.0).clamp(320.0, 960.0), 46.0),
            );
            let pointer_in_hud =
                show_hud && pointer_pos.is_some_and(|p| hud_rect.expand(16.0).contains(p));

            // Stage interaction
            let stage_resp = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            let mut hovered_link: Option<LinkTarget> = None;

            if !state.presentation.show_grid && state.presentation.blank == ScreenBlank::None {
                // Mouse wheel zoom (Ctrl+Wheel) or slide flip (plain wheel)
                let (ctrl_down, wheel_y) = ctx.input(|i| {
                    let raw_y: f32 = i
                        .raw
                        .events
                        .iter()
                        .filter_map(|e| match e {
                            egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                            _ => None,
                        })
                        .sum();
                    let wy = if raw_y.abs() > 0.05 {
                        raw_y
                    } else {
                        i.smooth_scroll_delta.y / 30.0
                    };
                    (i.modifiers.ctrl || i.modifiers.command, wy)
                });
                if !pointer_in_hud && wheel_y.abs() > 0.08 {
                    if ctrl_down {
                        let factor = (1.0 + wheel_y * 0.12).clamp(0.75, 1.35);
                        state.presentation.zoom_multiplier =
                            (state.presentation.zoom_multiplier * factor).clamp(1.0, 4.0);
                        if state.presentation.zoom_multiplier <= 1.01 {
                            state.presentation.zoom_multiplier = 1.0;
                            state.presentation.pan_offset = egui::Vec2::ZERO;
                        }
                    } else if state.presentation.zoom_multiplier <= 1.01
                        && now_time - state.presentation.last_wheel_nav_time >= WHEEL_NAV_COOLDOWN_SECS
                    {
                        let delta = if wheel_y < 0.0 { 1 } else { -1 };
                        let next = step_slide_index(
                            state.active_page,
                            delta,
                            page_count,
                            state.presentation.loop_slides,
                        );
                        navigate_to_slide(state, next, zoom_pct);
                        state.presentation.last_wheel_nav_time = now_time;
                    }
                }

                // Hover check for slide hyperlinks in Pointer mode
                if state.presentation.tool == PresenterTool::Pointer && !pointer_in_hud {
                    if let Some(p) = pointer_pos {
                        for link in &state.presentation.cached_links {
                            let lr = pdf_link_to_screen_rect(link, slide_rect, pw_pt, ph_pt);
                            if lr.contains(p) {
                                hovered_link = Some(link.target.clone());
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                break;
                            }
                        }
                    }
                }

                if !pointer_in_hud {
                    match state.presentation.tool {
                        PresenterTool::Pointer | PresenterTool::Laser => {
                            if state.presentation.zoom_multiplier > 1.01 && stage_resp.dragged() {
                                state.presentation.pan_offset += stage_resp.drag_delta();
                            } else if stage_resp.clicked() {
                                if let Some(target) = hovered_link {
                                    match target {
                                        LinkTarget::GoToPage(pg) => {
                                            navigate_to_slide(state, pg, zoom_pct);
                                        }
                                        LinkTarget::Uri(url) => {
                                            ctx.open_url(egui::OpenUrl::new_tab(url));
                                        }
                                        LinkTarget::Other(_) => {}
                                    }
                                } else {
                                    let next = step_slide_index(
                                        state.active_page,
                                        1,
                                        page_count,
                                        state.presentation.loop_slides,
                                    );
                                    navigate_to_slide(state, next, zoom_pct);
                                }
                            } else if stage_resp.secondary_clicked() {
                                let prev = step_slide_index(
                                    state.active_page,
                                    -1,
                                    page_count,
                                    state.presentation.loop_slides,
                                );
                                navigate_to_slide(state, prev, zoom_pct);
                            }
                        }
                        PresenterTool::Pen | PresenterTool::Highlighter => {
                            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                            let to_norm = |pos: egui::Pos2| -> (f32, f32) {
                                (
                                    ((pos.x - slide_rect.left()) / slide_rect.width().max(1.0))
                                        .clamp(0.0, 1.0),
                                    ((pos.y - slide_rect.top()) / slide_rect.height().max(1.0))
                                        .clamp(0.0, 1.0),
                                )
                            };
                            if stage_resp.drag_started_by(egui::PointerButton::Primary) {
                                if let Some(pos) = stage_resp.interact_pointer_pos() {
                                    let is_hl = state.presentation.tool == PresenterTool::Highlighter;
                                    let color = if is_hl {
                                        state.presentation.highlighter_color
                                    } else {
                                        state.presentation.pen_color
                                    };
                                    let width_norm = if is_hl { 0.024 } else { 0.0045 };
                                    state.presentation.active_stroke = Some(PresenterStroke {
                                        is_highlighter: is_hl,
                                        color,
                                        width_norm,
                                        points: vec![to_norm(pos)],
                                    });
                                }
                            }
                            if stage_resp.dragged_by(egui::PointerButton::Primary) {
                                if let (Some(pos), Some(st)) = (
                                    stage_resp.interact_pointer_pos(),
                                    state.presentation.active_stroke.as_mut(),
                                ) {
                                    let np = to_norm(pos);
                                    if st.points.last().is_none_or(|&(lx, ly)| {
                                        let dx = np.0 - lx;
                                        let dy = np.1 - ly;
                                        dx * dx + dy * dy > 0.000002
                                    }) {
                                        st.points.push(np);
                                    }
                                }
                            }
                            if stage_resp.drag_stopped() {
                                if let Some(st) = state.presentation.active_stroke.take() {
                                    state
                                        .presentation
                                        .annotations
                                        .entry(active_page)
                                        .or_default()
                                        .push(st);
                                }
                            }
                        }
                    }
                }
            } else if state.presentation.blank != ScreenBlank::None
                && !pointer_in_hud
                && stage_resp.clicked()
            {
                state.presentation.blank = ScreenBlank::None;
            }

            // Paint slide + transition + annotations
            let painter = ui.painter_at(viewport);
            let uv_full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let transition_t = if state.presentation.transition != SlideTransition::None {
                state
                    .presentation
                    .transition_started_at
                    .map(|st| (st.elapsed().as_secs_f32() / TRANSITION_DURATION_SECS).clamp(0.0, 1.0))
            } else {
                None
            };
            let animating = transition_t.is_some_and(|t| t < 1.0);
            if !animating && state.presentation.transition_started_at.is_some() {
                state.presentation.transition_started_at = None;
                state.presentation.transition_from_tex = None;
                state.presentation.transition_from_page = None;
            }

            if animating {
                let raw_t = transition_t.unwrap_or(1.0);
                let eased = 1.0 - (1.0 - raw_t).powi(3);
                match state.presentation.transition {
                    SlideTransition::None => {
                        draw_slide_surface(&painter, slide_rect, curr_tex.as_ref(), active_page, 255);
                    }
                    SlideTransition::Fade => {
                        if let Some(prev) = &state.presentation.transition_from_tex {
                            let prev_a = ((1.0 - eased) * 255.0).round() as u8;
                            painter.rect_filled(slide_rect, 0.0, egui::Color32::WHITE);
                            painter.image(
                                prev.id(),
                                slide_rect,
                                uv_full,
                                egui::Color32::from_white_alpha(prev_a),
                            );
                        }
                        let curr_a = (eased * 255.0).round() as u8;
                        draw_slide_surface(&painter, slide_rect, curr_tex.as_ref(), active_page, curr_a);
                    }
                    SlideTransition::Slide => {
                        let dir = state.presentation.transition_dir as f32;
                        let shift = viewport.width();
                        if let Some(prev) = &state.presentation.transition_from_tex {
                            let prev_rect = slide_rect.translate(egui::vec2(-dir * shift * eased, 0.0));
                            painter.image(prev.id(), prev_rect, uv_full, egui::Color32::WHITE);
                        }
                        let curr_rect = slide_rect.translate(egui::vec2(dir * shift * (1.0 - eased), 0.0));
                        draw_slide_surface(&painter, curr_rect, curr_tex.as_ref(), active_page, 255);
                    }
                }
            } else {
                draw_slide_surface(&painter, slide_rect, curr_tex.as_ref(), active_page, 255);
            }

            // Draw slide annotations (saved + active stroke)
            if let Some(saved) = state.presentation.annotations.get(&active_page) {
                draw_strokes(&painter, slide_rect, saved);
            }
            if let Some(active_st) = &state.presentation.active_stroke {
                draw_strokes(&painter, slide_rect, std::slice::from_ref(active_st));
            }

            // Draw subtle laser pointer trail & dot
            if state.presentation.tool == PresenterTool::Laser
                && !state.presentation.show_grid
                && state.presentation.blank == ScreenBlank::None
            {
                let trail = &state.presentation.laser_trail;
                for w in trail.windows(2) {
                    let (p0, t0) = w[0];
                    let (p1, t1) = w[1];
                    let age = now_time - t1;
                    let _ = t0;
                    let alpha = (1.0 - age / LASER_TRAIL_SECS).clamp(0.0, 1.0) as f32;
                    painter.line_segment(
                        [p0, p1],
                        egui::Stroke::new(
                            4.5 * alpha + 1.0,
                            egui::Color32::from_rgba_unmultiplied(255, 59, 48, (alpha * 170.0) as u8),
                        ),
                    );
                }
                if let Some(p) = pointer_pos {
                    painter.circle_filled(
                        p,
                        11.0,
                        egui::Color32::from_rgba_unmultiplied(255, 59, 48, 70),
                    );
                    painter.circle_filled(p, 5.0, egui::Color32::from_rgb(255, 59, 48));
                    painter.circle_filled(p, 2.2, egui::Color32::from_rgb(255, 224, 220));
                }
            }

            // Blank screen overlay
            if state.presentation.blank != ScreenBlank::None {
                let bcol = match state.presentation.blank {
                    ScreenBlank::Black => egui::Color32::BLACK,
                    ScreenBlank::White => egui::Color32::WHITE,
                    ScreenBlank::None => unreachable!(),
                };
                painter.rect_filled(viewport, 0.0, bcol);
                if recent_move {
                    let hint = match state.presentation.blank {
                        ScreenBlank::Black => "Black screen — press B or Esc to resume",
                        ScreenBlank::White => "White screen — press W or Esc to resume",
                        ScreenBlank::None => "",
                    };
                    let fg = match state.presentation.blank {
                        ScreenBlank::Black => egui::Color32::from_gray(160),
                        ScreenBlank::White => egui::Color32::from_gray(90),
                        ScreenBlank::None => egui::Color32::GRAY,
                    };
                    painter.text(
                        viewport.left_top() + egui::vec2(18.0, 16.0),
                        egui::Align2::LEFT_TOP,
                        hint,
                        egui::FontId::proportional(13.0),
                        fg,
                    );
                }
            }

            // Bottom 2px progress bar
            if state.presentation.show_progress_bar && state.presentation.blank == ScreenBlank::None {
                let frac = if page_count <= 1 {
                    1.0
                } else {
                    (active_page + 1) as f32 / page_count as f32
                };
                let bar_bg = egui::Rect::from_min_max(
                    egui::pos2(viewport.left(), viewport.bottom() - 3.0),
                    viewport.right_bottom(),
                );
                let bar_fg = egui::Rect::from_min_max(
                    bar_bg.min,
                    egui::pos2(bar_bg.left() + bar_bg.width() * frac, bar_bg.bottom()),
                );
                painter.rect_filled(bar_bg, 0.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 28));
                painter.rect_filled(bar_fg, 0.0, accent);
            }

            // Jump-to-slide toast pill (top-right)
            if !state.presentation.jump_buffer.is_empty() {
                let label = format!("Go to slide: {}_", state.presentation.jump_buffer);
                let toast_rect = egui::Rect::from_min_size(
                    egui::pos2(viewport.right() - 186.0, viewport.top() + 18.0),
                    egui::vec2(168.0, 34.0),
                );
                painter.rect_filled(
                    toast_rect,
                    8.0,
                    egui::Color32::from_rgba_unmultiplied(15, 18, 25, 225),
                );
                painter.rect_stroke(
                    toast_rect,
                    8.0,
                    egui::Stroke::new(1.0, accent),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    toast_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::monospace(13.5),
                    egui::Color32::WHITE,
                );
            }

            // Slide overview grid overlay
            if state.presentation.show_grid {
                show_slide_overview_grid(ui, state, viewport, accent, page_count, zoom_pct);
            }

            // Auto-hiding floating HUD pill
            if show_hud {
                show_presenter_hud(ui, state, viewport, accent, page_count, zoom_pct);
            }

            // Handle dropped PDF directly in presentation mode
            if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                draw_drop_overlay(
                    ui,
                    viewport.shrink(16.0),
                    accent,
                    "Drop PDF to Present",
                    "Opens and jumps straight to Slide 1",
                );
            }

            // Request repaint when animations, fading trail, timer, auto-advance, or pending renders are active
            if animating || !state.presentation.laser_trail.is_empty() {
                ctx.request_repaint_after(Duration::from_millis(16));
            } else if state.render_worker.has_pending() {
                ctx.request_repaint_after(Duration::from_millis(24));
            } else if show_hud || state.presentation.auto_advance_enabled || !state.presentation.timer_paused {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        });
}

fn draw_slide_surface(
    painter: &egui::Painter,
    rect: egui::Rect,
    tex: Option<&egui::TextureHandle>,
    page_index: usize,
    alpha: u8,
) {
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.rect_filled(rect, 0.0, egui::Color32::from_white_alpha(alpha));
    if let Some(t) = tex {
        painter.image(t.id(), rect, uv, egui::Color32::from_white_alpha(alpha));
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("Rendering Slide {}...", page_index + 1),
            egui::FontId::proportional(16.0),
            egui::Color32::from_gray(100),
        );
    }
}

fn show_empty_presentation_lobby(
    ui: &mut egui::Ui,
    state: &mut AppState,
    viewport: egui::Rect,
    accent: egui::Color32,
) {
    let text_col = match state.presentation.backdrop {
        PresentationBackdrop::White => egui::Color32::from_rgb(20, 24, 32),
        _ => egui::Color32::from_rgb(236, 240, 246),
    };
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            show_small_logotype(ui, &state.theme.active, 44.0)
                .on_hover_text("pede-ef - pdf editor");
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Presentation Mode")
                    .size(26.0)
                    .strong()
                    .color(text_col),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Drop a PDF here or pick a file to begin your slideshow.")
                    .color(text_col.linear_multiply(0.75)),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if small_icon_button(
                    ui,
                    IconKind::Present,
                    "Open PDF to Present...",
                    true,
                    accent,
                    "Choose a PDF file and start presenting immediately",
                )
                .clicked()
                {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("PDF", &["pdf"])
                        .pick_file()
                    {
                        state.open_path(&p);
                    }
                }
                if small_icon_button(
                    ui,
                    IconKind::ExitFullscreen,
                    "Exit Presentation (Esc)",
                    false,
                    accent,
                    "Return to the editor workspace",
                )
                .clicked()
                {
                    state.exit_presentation();
                }
            });
        });
    });

    if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Q)) {
        state.exit_presentation();
    }
    if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
        draw_drop_overlay(
            ui,
            viewport.shrink(16.0),
            accent,
            "Drop PDF to Present",
            "Opens directly in Presentation Mode",
        );
    }
}

/// Returns `true` if presentation mode was exited during keyboard handling.
fn handle_presentation_keyboard(
    ctx: &egui::Context,
    state: &mut AppState,
    page_count: usize,
    zoom_pct: u32,
) -> bool {
    if ctx.egui_wants_keyboard_input() {
        return false;
    }
    let (
        esc,
        shift_esc,
        key_q,
        next_key,
        prev_key,
        key_home,
        key_end,
        key_enter,
        key_b,
        key_period,
        key_w,
        key_comma,
        key_g,
        key_l,
        key_d,
        key_h,
        key_c,
        key_o,
        key_t,
        ctrl_z,
        key_plus,
        key_minus,
        digit_pressed,
    ) = ctx.input(|i| {
        let ctrl = i.modifiers.ctrl || i.modifiers.command;
        let shift = i.modifiers.shift;
        let next = i.key_pressed(egui::Key::ArrowRight)
            || i.key_pressed(egui::Key::ArrowDown)
            || i.key_pressed(egui::Key::PageDown)
            || i.key_pressed(egui::Key::Space)
            || (!ctrl && i.key_pressed(egui::Key::N));
        let prev = i.key_pressed(egui::Key::ArrowLeft)
            || i.key_pressed(egui::Key::ArrowUp)
            || i.key_pressed(egui::Key::PageUp)
            || i.key_pressed(egui::Key::Backspace)
            || (!ctrl && i.key_pressed(egui::Key::P));
        let digit_keys = [
            (egui::Key::Num0, '0'),
            (egui::Key::Num1, '1'),
            (egui::Key::Num2, '2'),
            (egui::Key::Num3, '3'),
            (egui::Key::Num4, '4'),
            (egui::Key::Num5, '5'),
            (egui::Key::Num6, '6'),
            (egui::Key::Num7, '7'),
            (egui::Key::Num8, '8'),
            (egui::Key::Num9, '9'),
        ];
        let mut digit = None;
        if !ctrl && !i.modifiers.alt {
            for (k, ch) in digit_keys {
                if i.key_pressed(k) {
                    digit = Some(ch);
                    break;
                }
            }
        }
        (
            i.key_pressed(egui::Key::Escape) && !shift,
            i.key_pressed(egui::Key::Escape) && shift,
            !ctrl && i.key_pressed(egui::Key::Q),
            next,
            prev,
            i.key_pressed(egui::Key::Home),
            i.key_pressed(egui::Key::End),
            i.key_pressed(egui::Key::Enter),
            !ctrl && i.key_pressed(egui::Key::B),
            i.key_pressed(egui::Key::Period),
            !ctrl && i.key_pressed(egui::Key::W),
            i.key_pressed(egui::Key::Comma),
            !ctrl && i.key_pressed(egui::Key::G),
            !ctrl && i.key_pressed(egui::Key::L),
            !ctrl && i.key_pressed(egui::Key::D),
            !ctrl && i.key_pressed(egui::Key::H),
            !ctrl && i.key_pressed(egui::Key::C),
            !ctrl && i.key_pressed(egui::Key::O),
            !ctrl && i.key_pressed(egui::Key::T),
            ctrl && i.key_pressed(egui::Key::Z),
            i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
            i.key_pressed(egui::Key::Minus),
            digit,
        )
    });

    if shift_esc || key_q {
        state.exit_presentation();
        return true;
    }
    if esc {
        if state.presentation.show_grid {
            state.presentation.show_grid = false;
        } else if state.presentation.blank != ScreenBlank::None {
            state.presentation.blank = ScreenBlank::None;
        } else if state.presentation.tool != PresenterTool::Pointer {
            state.presentation.tool = PresenterTool::Pointer;
        } else {
            state.exit_presentation();
            return true;
        }
        return false;
    }

    if let Some(d) = digit_pressed {
        if d == '0'
            && state.presentation.jump_buffer.is_empty()
            && state.presentation.zoom_multiplier > 1.01
        {
            state.presentation.zoom_multiplier = 1.0;
            state.presentation.pan_offset = egui::Vec2::ZERO;
        } else {
            state.presentation.push_jump_digit(d);
        }
        return false;
    }

    if key_enter {
        if !state.presentation.jump_buffer.is_empty() {
            if let Some(pg) = state.presentation.commit_jump_buffer(page_count) {
                navigate_to_slide(state, pg, zoom_pct);
            }
        } else {
            let next = step_slide_index(
                state.active_page,
                1,
                page_count,
                state.presentation.loop_slides,
            );
            navigate_to_slide(state, next, zoom_pct);
        }
        return false;
    }

    if next_key {
        let next = step_slide_index(
            state.active_page,
            1,
            page_count,
            state.presentation.loop_slides,
        );
        navigate_to_slide(state, next, zoom_pct);
    } else if prev_key {
        let prev = step_slide_index(
            state.active_page,
            -1,
            page_count,
            state.presentation.loop_slides,
        );
        navigate_to_slide(state, prev, zoom_pct);
    } else if key_home {
        navigate_to_slide(state, 0, zoom_pct);
    } else if key_end {
        navigate_to_slide(state, page_count.saturating_sub(1), zoom_pct);
    }

    if key_b || key_period {
        state.presentation.blank = if state.presentation.blank == ScreenBlank::Black {
            ScreenBlank::None
        } else {
            ScreenBlank::Black
        };
    } else if key_w || key_comma {
        state.presentation.blank = if state.presentation.blank == ScreenBlank::White {
            ScreenBlank::None
        } else {
            ScreenBlank::White
        };
    }

    if key_g {
        state.presentation.show_grid = !state.presentation.show_grid;
    }
    if key_l {
        state.presentation.tool = if state.presentation.tool == PresenterTool::Laser {
            PresenterTool::Pointer
        } else {
            PresenterTool::Laser
        };
    }
    if key_d {
        state.presentation.tool = if state.presentation.tool == PresenterTool::Pen {
            PresenterTool::Pointer
        } else {
            PresenterTool::Pen
        };
    }
    if key_h {
        state.presentation.tool = if state.presentation.tool == PresenterTool::Highlighter {
            PresenterTool::Pointer
        } else {
            PresenterTool::Highlighter
        };
    }
    if key_c {
        let pg = state.active_page;
        state.presentation.clear_page_strokes(pg);
    }
    if ctrl_z {
        let pg = state.active_page;
        state.presentation.undo_stroke(pg);
    }
    if key_o {
        state.presentation.auto_advance_enabled = !state.presentation.auto_advance_enabled;
        state.presentation.last_slide_change_at = Some(Instant::now());
    }
    if key_t {
        state.presentation.reset_timer();
    }
    if key_plus {
        state.presentation.zoom_multiplier = (state.presentation.zoom_multiplier * 1.2).clamp(1.0, 4.0);
    }
    if key_minus {
        state.presentation.zoom_multiplier = (state.presentation.zoom_multiplier / 1.2).clamp(1.0, 4.0);
        if state.presentation.zoom_multiplier <= 1.01 {
            state.presentation.zoom_multiplier = 1.0;
            state.presentation.pan_offset = egui::Vec2::ZERO;
        }
    }

    false
}

fn show_slide_overview_grid(
    ui: &mut egui::Ui,
    state: &mut AppState,
    viewport: egui::Rect,
    accent: egui::Color32,
    page_count: usize,
    zoom_pct: u32,
) {
    let overlay_rect = viewport;
    ui.painter().rect_filled(
        overlay_rect,
        0.0,
        egui::Color32::from_rgba_unmultiplied(10, 12, 18, 232),
    );

    let area_rect = overlay_rect.shrink2(egui::vec2(36.0, 40.0));
    let mut jump_to: Option<usize> = None;
    let mut close_grid = false;

    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                area_rect.min,
                egui::pos2(area_rect.right(), (area_rect.bottom() - 56.0).max(area_rect.top() + 60.0)),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );

    child_ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Slide Overview ({page_count} pages)"))
                .size(18.0)
                .strong()
                .color(egui::Color32::WHITE),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_icon_button(ui, IconKind::Close, "Close (Esc)", false, accent, "Close slide grid")
                .clicked()
            {
                close_grid = true;
            }
        });
    });
    child_ui.add_space(10.0);

    let avail_w = child_ui.available_width().max(240.0);
    let card_w = 196.0_f32;
    let gap = 14.0_f32;
    let cols = ((avail_w + gap) / (card_w + gap)).floor().max(1.0) as usize;
    let active_pg = state.active_page;

    egui::ScrollArea::vertical().show(&mut child_ui, |ui| {
        let mut idx = 0usize;
        while idx < page_count {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for _ in 0..cols {
                    if idx >= page_count {
                        break;
                    }
                    let p = idx;
                    let page_rev = state.page_revision(p);
                    let is_cur = p == active_pg;
                    let (card_rect, resp) =
                        ui.allocate_exact_size(egui::vec2(card_w, 146.0), egui::Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let bg = if is_cur {
                        accent.linear_multiply(0.28)
                    } else if resp.hovered() {
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                    } else {
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                    };
                    let stroke = if is_cur {
                        egui::Stroke::new(2.0, accent)
                    } else {
                        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 48))
                    };
                    ui.painter().rect(card_rect, 6.0, bg, stroke, egui::StrokeKind::Inside);

                    let thumb_area = egui::Rect::from_min_max(
                        card_rect.min + egui::vec2(8.0, 8.0),
                        egui::pos2(card_rect.right() - 8.0, card_rect.bottom() - 26.0),
                    );
                    let (pw, ph) = lookup_page_dims_pt(state, p);
                    let fit = compute_slide_fit_rect(thumb_area, pw, ph, 1.0, egui::Vec2::ZERO);
                    ui.painter().rect_filled(fit, 2.0, egui::Color32::WHITE);

                    if let Some(tex) = state.thumb_textures.get(&(page_rev, p)) {
                        ui.painter().image(
                            tex.id(),
                            fit,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    } else if ui.is_rect_visible(card_rect) {
                        if let Some(bytes) = &state.cached_pdf_bytes {
                            state.render_worker.submit(RenderJob {
                                key: TileCacheKey {
                                    doc_revision: page_rev,
                                    page_index: p,
                                    zoom_pct: 25,
                                    tile_rect: None,
                                },
                                is_thumbnail: true,
                                pdf_bytes: Arc::clone(bytes),
                                zoom: 0.25,
                            });
                        }
                    }

                    ui.painter().text(
                        egui::pos2(card_rect.center().x, card_rect.bottom() - 13.0),
                        egui::Align2::CENTER_CENTER,
                        format!("Slide {}", p + 1),
                        egui::FontId::proportional(11.5),
                        if is_cur {
                            egui::Color32::WHITE
                        } else {
                            egui::Color32::from_gray(205)
                        },
                    );

                    if resp.clicked() {
                        jump_to = Some(p);
                        close_grid = true;
                    }
                    idx += 1;
                }
            });
            ui.add_space(gap);
        }
    });

    if let Some(pg) = jump_to {
        navigate_to_slide(state, pg, zoom_pct);
    }
    if close_grid {
        state.presentation.show_grid = false;
    }
}

fn show_presenter_hud(
    ui: &mut egui::Ui,
    state: &mut AppState,
    viewport: egui::Rect,
    accent: egui::Color32,
    page_count: usize,
    zoom_pct: u32,
) {
    let hud_bg = egui::Color32::from_rgba_unmultiplied(18, 21, 29, 224);
    let hud_border = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 42);
    let text_col = egui::Color32::from_rgb(236, 240, 246);

    egui::Area::new(egui::Id::unique("pede_ef_presentation_hud"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -14.0))
        .show(ui.ctx(), |ui| {
            let mut visuals = ui.visuals().clone();
            visuals.override_text_color = Some(text_col);
            visuals.widgets.noninteractive.fg_stroke.color = text_col;
            visuals.widgets.inactive.fg_stroke.color = text_col;
            visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.inactive.weak_bg_fill =
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18);
            visuals.widgets.hovered.bg_fill =
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 34);
            visuals.widgets.inactive.bg_stroke =
                egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 26));
            ui.style_mut().visuals = visuals;

            egui::Frame::NONE
                .fill(hud_bg)
                .stroke(egui::Stroke::new(1.0, hud_border))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let max_w = (viewport.width() - 48.0).max(280.0);
                        ui.set_max_width(max_w);

                        // Navigation group
                        if small_icon_button(
                            ui,
                            IconKind::ChevronLeft,
                            "",
                            false,
                            accent,
                            "Previous slide (Left / Up / PageUp / P)",
                        )
                        .clicked()
                        {
                            let prev = step_slide_index(
                                state.active_page,
                                -1,
                                page_count,
                                state.presentation.loop_slides,
                            );
                            navigate_to_slide(state, prev, zoom_pct);
                        }
                        if ui
                            .button(
                                egui::RichText::new(format!(
                                    "{} / {}",
                                    state.active_page + 1,
                                    page_count
                                ))
                                .monospace()
                                .size(12.0),
                            )
                            .on_hover_text("Click to open Slide Overview Grid (G)")
                            .clicked()
                        {
                            state.presentation.show_grid = !state.presentation.show_grid;
                        }
                        if small_icon_button(
                            ui,
                            IconKind::ChevronRight,
                            "",
                            false,
                            accent,
                            "Next slide (Right / Down / Space / PageDown / N)",
                        )
                        .clicked()
                        {
                            let next = step_slide_index(
                                state.active_page,
                                1,
                                page_count,
                                state.presentation.loop_slides,
                            );
                            navigate_to_slide(state, next, zoom_pct);
                        }

                        ui.separator();

                        // Presenter tools
                        if small_icon_button(
                            ui,
                            IconKind::Select,
                            "",
                            state.presentation.tool == PresenterTool::Pointer,
                            accent,
                            "Pointer (Esc)",
                        )
                        .clicked()
                        {
                            state.presentation.tool = PresenterTool::Pointer;
                        }
                        if small_icon_button(
                            ui,
                            IconKind::Laser,
                            "",
                            state.presentation.tool == PresenterTool::Laser,
                            egui::Color32::from_rgb(255, 59, 48),
                            "Laser Pointer (L)",
                        )
                        .clicked()
                        {
                            state.presentation.tool =
                                if state.presentation.tool == PresenterTool::Laser {
                                    PresenterTool::Pointer
                                } else {
                                    PresenterTool::Laser
                                };
                        }
                        if small_icon_button(
                            ui,
                            IconKind::Pen,
                            "",
                            state.presentation.tool == PresenterTool::Pen,
                            accent,
                            "Pen Annotation (D)",
                        )
                        .clicked()
                        {
                            state.presentation.tool =
                                if state.presentation.tool == PresenterTool::Pen {
                                    PresenterTool::Pointer
                                } else {
                                    PresenterTool::Pen
                                };
                        }
                        if small_icon_button(
                            ui,
                            IconKind::Highlighter,
                            "",
                            state.presentation.tool == PresenterTool::Highlighter,
                            egui::Color32::from_rgb(250, 204, 21),
                            "Highlighter (H)",
                        )
                        .clicked()
                        {
                            state.presentation.tool =
                                if state.presentation.tool == PresenterTool::Highlighter {
                                    PresenterTool::Pointer
                                } else {
                                    PresenterTool::Highlighter
                                };
                        }

                        if matches!(
                            state.presentation.tool,
                            PresenterTool::Pen | PresenterTool::Highlighter
                        ) {
                            let is_hl = state.presentation.tool == PresenterTool::Highlighter;
                            let swatches: [[u8; 4]; 4] = if is_hl {
                                [
                                    [250, 204, 21, 115],
                                    [52, 211, 153, 115],
                                    [96, 165, 250, 115],
                                    [244, 114, 182, 115],
                                ]
                            } else {
                                [
                                    [239, 68, 68, 255],
                                    [59, 130, 246, 255],
                                    [34, 197, 94, 255],
                                    [255, 255, 255, 255],
                                ]
                            };
                            for sw in swatches {
                                let (r, resp) =
                                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                                let active_sw = if is_hl {
                                    state.presentation.highlighter_color == sw
                                } else {
                                    state.presentation.pen_color == sw
                                };
                                let fill = egui::Color32::from_rgba_unmultiplied(sw[0], sw[1], sw[2], 255);
                                ui.painter().circle_filled(r.center(), 6.0, fill);
                                if active_sw {
                                    ui.painter().circle_stroke(
                                        r.center(),
                                        6.8,
                                        egui::Stroke::new(1.5, egui::Color32::WHITE),
                                    );
                                }
                                if resp.clicked() {
                                    if is_hl {
                                        state.presentation.highlighter_color = sw;
                                    } else {
                                        state.presentation.pen_color = sw;
                                    }
                                }
                            }
                            if small_icon_button(
                                ui,
                                IconKind::Undo,
                                "",
                                false,
                                accent,
                                "Undo last stroke (Ctrl+Z)",
                            )
                            .clicked()
                            {
                                let pg = state.active_page;
                                state.presentation.undo_stroke(pg);
                            }
                            if small_icon_button(
                                ui,
                                IconKind::Eraser,
                                "",
                                false,
                                accent,
                                "Clear slide annotations (C)",
                            )
                            .clicked()
                            {
                                let pg = state.active_page;
                                state.presentation.clear_page_strokes(pg);
                            }
                        }

                        ui.separator();

                        // Screen blanking, overview grid, zoom reset
                        if small_icon_button(
                            ui,
                            IconKind::BlackScreen,
                            "",
                            state.presentation.blank != ScreenBlank::None,
                            accent,
                            "Blank screen: Black (B) / White (W)",
                        )
                        .clicked()
                        {
                            state.presentation.blank =
                                if state.presentation.blank == ScreenBlank::Black {
                                    ScreenBlank::None
                                } else {
                                    ScreenBlank::Black
                                };
                        }
                        if small_icon_button(
                            ui,
                            IconKind::LayoutGrid,
                            "",
                            state.presentation.show_grid,
                            accent,
                            "Slide Overview Grid (G)",
                        )
                        .clicked()
                        {
                            state.presentation.show_grid = !state.presentation.show_grid;
                        }
                        if state.presentation.zoom_multiplier > 1.01
                            && small_icon_button(
                                ui,
                                IconKind::FitPage,
                                &format!("{:.0}%", state.presentation.zoom_multiplier * 100.0),
                                true,
                                accent,
                                "Reset Zoom to Fit Screen (0)",
                            )
                            .clicked()
                        {
                            state.presentation.zoom_multiplier = 1.0;
                            state.presentation.pan_offset = egui::Vec2::ZERO;
                        }

                        // Presentation options popover
                        let opt_resp = ui.menu_button("Options", |ui| {
                            ui.strong("Backdrop");
                            let mut prefs_changed = false;
                            ui.horizontal(|ui| {
                                for b in PresentationBackdrop::ALL {
                                    if ui
                                        .selectable_value(&mut state.presentation.backdrop, b, b.label())
                                        .changed()
                                    {
                                        prefs_changed = true;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.strong("Transition");
                            ui.horizontal(|ui| {
                                for t in SlideTransition::ALL {
                                    if ui
                                        .selectable_value(&mut state.presentation.transition, t, t.label())
                                        .changed()
                                    {
                                        prefs_changed = true;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.strong("Slideshow");
                            ui.checkbox(&mut state.presentation.show_progress_bar, "Show progress bar");
                            ui.checkbox(&mut state.presentation.loop_slides, "Loop slides");
                            ui.horizontal(|ui| {
                                ui.checkbox(
                                    &mut state.presentation.auto_advance_enabled,
                                    "Auto-advance (O)",
                                );
                                ui.add(
                                    egui::DragValue::new(&mut state.presentation.auto_advance_secs)
                                        .speed(0.5)
                                        .range(1.0..=120.0)
                                        .suffix("s"),
                                );
                            });
                            if prefs_changed {
                                state.save_display_prefs();
                            }
                        });
                        state.presentation.show_hud_settings = opt_resp.inner.is_some();

                        // Timer readout (click to pause/resume, right-click to reset)
                        let timer_lbl = format_elapsed(state.presentation.elapsed_secs());
                        let timer_resp = small_icon_button(
                            ui,
                            IconKind::Timer,
                            &timer_lbl,
                            state.presentation.timer_paused,
                            egui::Color32::from_rgb(245, 158, 11),
                            "Elapsed time (click: pause/resume, right-click or T: reset)",
                        );
                        if timer_resp.clicked() {
                            state.presentation.toggle_timer_pause();
                        }
                        if timer_resp.secondary_clicked() {
                            state.presentation.reset_timer();
                        }

                        ui.separator();

                        // Exit presentation
                        if small_icon_button(
                            ui,
                            IconKind::ExitFullscreen,
                            "Exit",
                            false,
                            egui::Color32::from_rgb(239, 68, 68),
                            "Exit Presentation Mode (Esc / Q)",
                        )
                        .clicked()
                        {
                            state.exit_presentation();
                        }
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_slide_index_respects_bounds_and_looping() {
        assert_eq!(step_slide_index(0, -1, 5, false), 0);
        assert_eq!(step_slide_index(4, 1, 5, false), 4);
        assert_eq!(step_slide_index(0, -1, 5, true), 4);
        assert_eq!(step_slide_index(4, 1, 5, true), 0);
        assert_eq!(step_slide_index(2, 1, 5, false), 3);
        assert_eq!(step_slide_index(0, 1, 0, true), 0);
    }

    #[test]
    fn fit_rect_preserves_aspect_ratio_and_zoom() {
        let vp = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 1080.0));
        // Landscape 16:9 slide fills screen exactly
        let r1 = compute_slide_fit_rect(vp, 960.0, 540.0, 1.0, egui::Vec2::ZERO);
        assert!((r1.width() - 1920.0).abs() < 0.5);
        assert!((r1.height() - 1080.0).abs() < 0.5);

        // Portrait A4 letterboxed cleanly inside 16:9
        let r2 = compute_slide_fit_rect(vp, 595.0, 842.0, 1.0, egui::Vec2::ZERO);
        assert!((r2.height() - 1080.0).abs() < 0.5);
        assert!(r2.width() < 1920.0);
        let orig_ratio = 595.0 / 842.0;
        let fit_ratio = r2.width() / r2.height();
        assert!((fit_ratio - orig_ratio as f32).abs() < 0.01);

        // Zoom 2x doubles dimensions
        let r3 = compute_slide_fit_rect(vp, 960.0, 540.0, 2.0, egui::vec2(10.0, -20.0));
        assert!((r3.width() - 3840.0).abs() < 0.5);
        assert!((r3.center().x - 970.0).abs() < 0.5);
    }

    #[test]
    fn presentation_render_zoom_rounds_to_5_percent_bucket() {
        let vp = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 1080.0));
        let (zoom, pct) = compute_presentation_render_zoom(vp, 960.0, 540.0, 1.0);
        assert_eq!(pct % 5, 0);
        assert!((zoom * 100.0 - pct as f32).abs() < 0.01);
        assert!(pct >= 140 && pct <= 160);
    }

    #[test]
    fn jump_buffer_parses_one_based_and_clamps() {
        let mut ps = PresentationState::default();
        ps.push_jump_digit('3');
        assert_eq!(ps.commit_jump_buffer(10), Some(2));
        assert!(ps.jump_buffer.is_empty());

        ps.push_jump_digit('9');
        ps.push_jump_digit('9');
        assert_eq!(ps.commit_jump_buffer(5), Some(4));

        ps.push_jump_digit('0');
        assert_eq!(ps.commit_jump_buffer(5), Some(0));
        assert_eq!(ps.commit_jump_buffer(5), None);
    }

    #[test]
    fn enter_exit_restores_previous_fullscreen_state() {
        let mut ps = PresentationState::default();
        ps.enter(true);
        assert!(ps.active);
        assert!(ps.exit());
        assert!(!ps.active);

        ps.enter(false);
        assert!(!ps.exit());
    }

    #[test]
    fn undo_and_clear_strokes_per_page() {
        let mut ps = PresentationState::default();
        ps.annotations.entry(0).or_default().push(PresenterStroke {
            is_highlighter: false,
            color: [255, 0, 0, 255],
            width_norm: 0.005,
            points: vec![(0.1, 0.1), (0.5, 0.5)],
        });
        ps.annotations.entry(1).or_default().push(PresenterStroke {
            is_highlighter: true,
            color: [255, 255, 0, 120],
            width_norm: 0.02,
            points: vec![(0.2, 0.2), (0.8, 0.2)],
        });
        ps.undo_stroke(0);
        assert!(ps.annotations.get(&0).unwrap().is_empty());
        assert_eq!(ps.annotations.get(&1).unwrap().len(), 1);
        ps.clear_page_strokes(1);
        assert!(!ps.annotations.contains_key(&1));
    }
}
