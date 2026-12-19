use crate::config::{ClientConfig, load_strokes_autosave, save_strokes_autosave};
use crate::gestures::TouchGestureState;
use crate::icons::{Icon, icon_button, paint_icon};
use crate::win_stylus;
use crate::ui::{
    PEN_PALETTE, adapt_ink_for_theme, chip_button, color_swatch, pill_frame, width_dot,
};
use eframe::egui::{
    self, Align2, Area, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect as EguiRect, Sense,
    Stroke as EguiStroke, StrokeKind, Vec2,
};
use ink_engine::{
    canvas::InkDocument,
    filter::OneEuroFilter,
    gesture::{
        DoubleTapDetector, is_scratch_out_gesture, rects_intersect, stroke_bounds, try_snap_shape,
    },
    spline::{RenderedSample, interpolate_stroke},
};
use ink_protocol::{CanvasMode, Message, PaperStyle, Rect, Stroke, StrokePoint, ToolKind};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

const ROTATE_HANDLE_OFFSET: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTool {
    Pen,
    Highlighter,
    Line,
    Rect,
    Eraser,
    Select,
    Pan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaperTheme {
    White,
    WarmCream,
    DarkSlate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResizeHandle {
    NW,
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
}

impl ResizeHandle {
    const ALL: [Self; 8] = [
        Self::NW,
        Self::N,
        Self::NE,
        Self::E,
        Self::SE,
        Self::S,
        Self::SW,
        Self::W,
    ];

    fn screen_pos(self, r: EguiRect) -> Pos2 {
        match self {
            Self::NW => r.left_top(),
            Self::N => Pos2::new(r.center().x, r.top()),
            Self::NE => r.right_top(),
            Self::E => Pos2::new(r.right(), r.center().y),
            Self::SE => r.right_bottom(),
            Self::S => Pos2::new(r.center().x, r.bottom()),
            Self::SW => r.left_bottom(),
            Self::W => Pos2::new(r.left(), r.center().y),
        }
    }

    fn cursor(self) -> CursorIcon {
        match self {
            Self::NW | Self::SE => CursorIcon::ResizeNwSe,
            Self::NE | Self::SW => CursorIcon::ResizeNeSw,
            Self::N | Self::S => CursorIcon::ResizeVertical,
            Self::E | Self::W => CursorIcon::ResizeHorizontal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectDragMode {
    None,
    Marquee,
    Move,
    Scale(ResizeHandle),
    Rotate,
}

struct CachedStroke {
    bounds: Rect,
    samples: Vec<RenderedSample>,
    color: Color32,
}

enum NetEvent {
    Discovered(Result<Vec<(SocketAddr, String)>, String>),
    Paired(Result<(SocketAddr, String), String>),
    Sent(Result<u64, String>),
}

pub struct SurfaceApp {
    doc: InkDocument,
    render_cache: HashMap<u64, CachedStroke>,
    tool: ActiveTool,
    canvas_mode: CanvasMode,
    paper_style: PaperStyle,
    paper_theme: PaperTheme,
    pen_color: [u8; 4],
    highlighter_color: [u8; 4],
    pen_width: f32,
    pen_only_draw: bool,

    show_paper_menu: bool,
    show_lan_menu: bool,
    clear_armed_until: Option<Instant>,

    pan: Vec2,
    zoom: f32,
    touch: TouchGestureState,

    active_stroke: Option<Stroke>,
    active_filter: OneEuroFilter,
    stroke_start: Instant,
    last_pen_move_pos: Option<Pos2>,
    last_pen_move_time: Instant,
    snapped_current: bool,

    shape_start: Option<Pos2>,
    shape_end: Option<Pos2>,
    double_tap: DoubleTapDetector,
    epoch: Instant,

    selected_ids: Vec<u64>,
    lock_aspect_ratio: bool,
    select_mode: SelectDragMode,
    select_start: Option<Pos2>,
    select_current: Option<Pos2>,
    last_drag_world: Option<Pos2>,
    rotate_center: Pos2,
    rotate_start_angle: f32,
    rotate_applied_rad: f32,
    dirty_autosave: bool,

    config: ClientConfig,
    host_input: String,
    pin_input: String,
    toast: Option<(String, Instant)>,
    ack_flash_until: Option<Instant>,
    next_req_id: u64,
    tx: Sender<NetEvent>,
    rx: Receiver<NetEvent>,
}

impl SurfaceApp {
    pub fn new() -> Self {
        let config = ClientConfig::load();
        let paired = config.auth_token.is_some();
        let host_input = config.host_addr.map(|a| a.to_string()).unwrap_or_default();
        let (tx, rx) = mpsc::channel();

        let mut doc = InkDocument::new();
        let restored = load_strokes_autosave();
        let restored_count = restored.len();
        if !restored.is_empty() {
            doc.load_strokes(restored);
        }

        let mut app = Self {
            doc,
            render_cache: HashMap::new(),
            tool: ActiveTool::Pen,
            canvas_mode: CanvasMode::Infinite,
            paper_style: PaperStyle::Grid,
            paper_theme: PaperTheme::WarmCream,
            pen_color: PEN_PALETTE[0],
            highlighter_color: PEN_PALETTE[6],
            pen_width: 3.0,
            pen_only_draw: cfg!(target_os = "windows"),
            show_paper_menu: false,
            show_lan_menu: !paired,
            clear_armed_until: None,
            pan: Vec2::ZERO,
            zoom: 1.0,
            touch: TouchGestureState::default(),
            active_stroke: None,
            active_filter: OneEuroFilter::default(),
            stroke_start: Instant::now(),
            last_pen_move_pos: None,
            last_pen_move_time: Instant::now(),
            snapped_current: false,
            shape_start: None,
            shape_end: None,
            double_tap: DoubleTapDetector::default(),
            epoch: Instant::now(),
            selected_ids: Vec::new(),
            lock_aspect_ratio: false,
            select_mode: SelectDragMode::None,
            select_start: None,
            select_current: None,
            last_drag_world: None,
            rotate_center: Pos2::ZERO,
            rotate_start_angle: 0.0,
            rotate_applied_rad: 0.0,
            dirty_autosave: false,
            config,
            host_input,
            pin_input: String::new(),
            toast: None,
            ack_flash_until: None,
            next_req_id: 1,
            tx,
            rx,
        };
        if restored_count > 0 {
            app.show_toast(format!("Restored {restored_count} stroke(s)"));
        }
        app
    }

    fn is_dark(&self) -> bool {
        self.paper_theme == PaperTheme::DarkSlate
    }

    fn active_color(&self) -> [u8; 4] {
        if self.tool == ActiveTool::Highlighter {
            self.highlighter_color
        } else {
            self.pen_color
        }
    }

    fn active_color_mut(&mut self) -> &mut [u8; 4] {
        if self.tool == ActiveTool::Highlighter {
            &mut self.highlighter_color
        } else {
            &mut self.pen_color
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(2)));
    }

    fn invalidate_cache(&mut self, ids: &[u64]) {
        for id in ids {
            self.render_cache.remove(id);
        }
    }

    fn selection_bounds(&self) -> Option<Rect> {
        let sel = self.doc.strokes_by_ids(&self.selected_ids);
        InkDocument::compute_bounds(&sel, 8.0)
    }

    fn selection_screen_rect(&self, origin: Pos2) -> Option<EguiRect> {
        let b = self.selection_bounds()?;
        let tl = self.world_to_screen(Pos2::new(b.x, b.y), origin);
        let br = self.world_to_screen(Pos2::new(b.x + b.width, b.y + b.height), origin);
        Some(EguiRect::from_two_pos(tl, br))
    }

    fn rotate_handle_screen_pos(&self, origin: Pos2) -> Option<Pos2> {
        let r = self.selection_screen_rect(origin)?;
        Some(Pos2::new(r.center().x, r.top() - ROTATE_HANDLE_OFFSET))
    }

    fn screen_to_world(&self, pos: Pos2, origin: Pos2) -> Pos2 {
        Pos2::new(
            (pos.x - origin.x - self.pan.x) / self.zoom,
            (pos.y - origin.y - self.pan.y) / self.zoom,
        )
    }

    fn world_to_screen(&self, pos: Pos2, origin: Pos2) -> Pos2 {
        Pos2::new(
            pos.x * self.zoom + origin.x + self.pan.x,
            pos.y * self.zoom + origin.y + self.pan.y,
        )
    }

    fn fit_all_to_view(&mut self, viewport: EguiRect) {
        let Some(b) = InkDocument::compute_bounds(self.doc.strokes(), 64.0) else {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
            return;
        };
        let zx = viewport.width() / b.width.max(1.0);
        let zy = viewport.height() / b.height.max(1.0);
        self.zoom = zx.min(zy).clamp(0.25, 2.0);
        let world_cx = b.x + b.width * 0.5;
        let world_cy = b.y + b.height * 0.5;
        self.pan = Vec2::new(
            viewport.width() * 0.5 - world_cx * self.zoom,
            viewport.height() * 0.5 - world_cy * self.zoom,
        );
        self.show_toast("Zoomed to fit");
    }

    fn apply_zoom(&mut self, factor: f32, center: Pos2, origin: Pos2) {
        let new_zoom = (self.zoom * factor).clamp(0.25, 4.0);
        if (new_zoom - self.zoom).abs() < 1e-4 {
            return;
        }
        let world_before = self.screen_to_world(center, origin);
        self.zoom = new_zoom;
        let screen_after = self.world_to_screen(world_before, origin);
        self.pan += center - screen_after;
    }

    fn display_color(&self, rgba: [u8; 4], tool: ToolKind) -> Color32 {
        let [r, g, b, a] = adapt_ink_for_theme(rgba, self.is_dark());
        let alpha = match tool {
            ToolKind::Pen => a,
            ToolKind::Highlighter => a.min(96),
        };
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    }

    fn build_cache_entry(&self, stroke: &Stroke) -> Option<CachedStroke> {
        let bounds = stroke_bounds(stroke)?;
        let samples = interpolate_stroke(&stroke.points, stroke.base_width, 3);
        Some(CachedStroke {
            bounds,
            samples,
            color: self.display_color(stroke.color, stroke.tool),
        })
    }

    fn snap_line(a: Pos2, b: Pos2, snap: bool) -> Pos2 {
        if !snap {
            return b;
        }
        let d = b - a;
        let len = d.length();
        if len < 1.0 {
            return b;
        }
        let step = std::f32::consts::PI / 12.0;
        let angle = (d.y.atan2(d.x) / step).round() * step;
        Pos2::new(a.x + len * angle.cos(), a.y + len * angle.sin())
    }

    fn hit_test_resize_handle(&self, pos: Pos2, origin: Pos2) -> Option<ResizeHandle> {
        let sel_rect = self.selection_screen_rect(origin)?;
        ResizeHandle::ALL
            .into_iter()
            .find(|h| pos.distance(h.screen_pos(sel_rect)) <= 24.0)
    }

    fn hit_test_rotate_handle(&self, pos: Pos2, origin: Pos2) -> bool {
        self.rotate_handle_screen_pos(origin)
            .is_some_and(|rp| pos.distance(rp) <= 22.0)
    }

    fn apply_handle_scale(&mut self, handle: ResizeHandle, w: Pos2, lock_ratio: bool) {
        let Some(b) = self.selection_bounds() else {
            return;
        };
        let min_dim = 16.0_f32;
        let (x0, y0, x1, y1) = (b.x, b.y, b.x + b.width, b.y + b.height);
        if b.width < 4.0 || b.height < 4.0 {
            return;
        }

        let (ax, ay, mut sx, mut sy) = match handle {
            ResizeHandle::SE => (x0, y0, (w.x - x0).max(min_dim) / b.width, (w.y - y0).max(min_dim) / b.height),
            ResizeHandle::NW => (x1, y1, (x1 - w.x).max(min_dim) / b.width, (y1 - w.y).max(min_dim) / b.height),
            ResizeHandle::NE => (x0, y1, (w.x - x0).max(min_dim) / b.width, (y1 - w.y).max(min_dim) / b.height),
            ResizeHandle::SW => (x1, y0, (x1 - w.x).max(min_dim) / b.width, (w.y - y0).max(min_dim) / b.height),
            ResizeHandle::E => (x0, y0, (w.x - x0).max(min_dim) / b.width, 1.0),
            ResizeHandle::W => (x1, y0, (x1 - w.x).max(min_dim) / b.width, 1.0),
            ResizeHandle::S => (x0, y0, 1.0, (w.y - y0).max(min_dim) / b.height),
            ResizeHandle::N => (x0, y1, 1.0, (y1 - w.y).max(min_dim) / b.height),
        };

        if lock_ratio {
            let uniform = match handle {
                ResizeHandle::E | ResizeHandle::W => sx,
                ResizeHandle::N | ResizeHandle::S => sy,
                _ => (sx + sy) * 0.5,
            };
            sx = uniform;
            sy = uniform;
        }

        sx = sx.clamp(0.5, 2.0);
        sy = sy.clamp(0.5, 2.0);
        let ids = self.selected_ids.clone();
        self.doc.scale_strokes_live(&ids, ax, ay, sx, sy);
        self.invalidate_cache(&ids);
        self.dirty_autosave = true;
    }

    fn trigger_discover(&mut self, ctx: &egui::Context) {
        self.show_toast("Searching LAN...");
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = ink_net::discover_hosts(Duration::from_secs(2))
                .map(|list| list.into_iter().map(|(a, r)| (a, r.host_name)).collect())
                .map_err(|e| e.to_string());
            let _ = tx.send(NetEvent::Discovered(res));
            ctx.request_repaint();
        });
    }

    fn trigger_pair(&mut self, ctx: &egui::Context) {
        let Ok(addr) = self.host_input.trim().parse::<SocketAddr>() else {
            self.show_toast("Invalid IP:PORT");
            return;
        };
        let pin = self.pin_input.trim().to_string();
        if pin.len() != 6 {
            self.show_toast("Enter 6-digit PIN");
            return;
        }
        self.show_toast(format!("Pairing with {addr}..."));
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = ink_net::pair_with_host(addr, "surface-go", &pin)
                .map(|token| (addr, token))
                .map_err(|e| e.to_string());
            let _ = tx.send(NetEvent::Paired(res));
            ctx.request_repaint();
        });
    }

    fn send_strokes(&mut self, ctx: &egui::Context, strokes: Vec<Stroke>, mark_sent: bool) {
        if strokes.is_empty() {
            self.show_toast("Nothing to send");
            return;
        }
        let (Some(addr), Some(token)) = (self.config.host_addr, self.config.auth_token.clone())
        else {
            self.show_lan_menu = true;
            self.show_toast("Pair with Ubuntu first");
            return;
        };
        let Some(bounds) = InkDocument::compute_bounds(&strokes, 24.0) else {
            return;
        };

        let req_id = self.next_req_id;
        self.next_req_id += 1;
        if mark_sent {
            self.doc.mark_sent();
        }
        self.show_toast(format!("Sending {} stroke(s)...", strokes.len()));

        let msg = Message::PushVectors {
            request_id: req_id,
            bounds,
            strip_background: true,
            strokes,
        };
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = ink_net::send_authenticated(addr, "surface-go", &token, &msg)
                .and_then(|reply| match reply {
                    Message::Ack { ok: true, request_id, .. } => Ok(request_id),
                    Message::Ack { error, .. } => anyhow::bail!(error.unwrap_or_default()),
                    other => anyhow::bail!("unexpected reply: {other:?}"),
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(NetEvent::Sent(res));
            ctx.request_repaint();
        });
    }

    fn poll_net_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                NetEvent::Discovered(Ok(hosts)) => {
                    if let Some((addr, name)) = hosts.first() {
                        self.host_input = addr.to_string();
                        self.config.host_addr = Some(*addr);
                        self.show_toast(format!("Found {name} ({addr})"));
                    } else {
                        self.show_toast("No Ubuntu host found");
                    }
                }
                NetEvent::Discovered(Err(e)) => self.show_toast(format!("Discovery error: {e}")),
                NetEvent::Paired(Ok((addr, token))) => {
                    self.config.host_addr = Some(addr);
                    self.config.auth_token = Some(token);
                    self.config.save();
                    self.pin_input.clear();
                    self.show_lan_menu = false;
                    self.show_toast("Paired with Ubuntu ✓");
                }
                NetEvent::Paired(Err(e)) => self.show_toast(format!("Pair failed: {e}")),
                NetEvent::Sent(Ok(_)) => {
                    self.show_toast("Copied to Ubuntu clipboard ✓");
                    self.ack_flash_until = Some(Instant::now() + Duration::from_millis(600));
                }
                NetEvent::Sent(Err(e)) => self.show_toast(format!("Send failed: {e}")),
            }
        }
    }

    fn draw_paper_background(&self, painter: &egui::Painter, rect: EguiRect) {
        let (bg, guide) = match self.paper_theme {
            PaperTheme::White => (Color32::WHITE, Color32::from_rgb(226, 232, 240)),
            PaperTheme::WarmCream => (
                Color32::from_rgb(252, 250, 244),
                Color32::from_rgb(226, 222, 212),
            ),
            PaperTheme::DarkSlate => (
                Color32::from_rgb(24, 28, 36),
                Color32::from_rgb(44, 51, 64),
            ),
        };
        painter.rect_filled(rect, CornerRadius::ZERO, bg);

        let step = (28.0 * self.zoom).max(10.0);
        let ox = (self.pan.x % step + step) % step;
        let oy = (self.pan.y % step + step) % step;

        match self.paper_style {
            PaperStyle::Blank => {}
            PaperStyle::Ruled => {
                let mut y = rect.top() + oy;
                while y < rect.bottom() {
                    painter.line_segment(
                        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                        EguiStroke::new(1.0_f32, guide),
                    );
                    y += step;
                }
            }
            PaperStyle::Grid => {
                let mut x = rect.left() + ox;
                while x < rect.right() {
                    painter.line_segment(
                        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                        EguiStroke::new(1.0_f32, guide),
                    );
                    x += step;
                }
                let mut y = rect.top() + oy;
                while y < rect.bottom() {
                    painter.line_segment(
                        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                        EguiStroke::new(1.0_f32, guide),
                    );
                    y += step;
                }
            }
            PaperStyle::DotGrid => {
                let dot_r = (1.3 * self.zoom).clamp(0.8, 2.5);
                let mut y = rect.top() + oy;
                while y < rect.bottom() {
                    let mut x = rect.left() + ox;
                    while x < rect.right() {
                        painter.circle_filled(Pos2::new(x, y), dot_r, guide);
                        x += step;
                    }
                    y += step;
                }
            }
        }

        if self.canvas_mode == CanvasMode::A4 {
            let a4_w = 794.0;
            let a4_h = 1123.0;
            let gap = 36.0;
            let border = if self.is_dark() {
                Color32::from_rgb(72, 82, 102)
            } else {
                Color32::from_rgb(175, 188, 206)
            };
            for page_idx in 0..8 {
                let y0 = 24.0 + page_idx as f32 * (a4_h + gap);
                let p0 = self.world_to_screen(Pos2::new(40.0, y0), rect.min);
                let p1 = self.world_to_screen(Pos2::new(40.0 + a4_w, y0 + a4_h), rect.min);
                let page_rect = EguiRect::from_two_pos(p0, p1);
                if page_rect.intersects(rect) {
                    painter.rect_stroke(
                        page_rect,
                        CornerRadius::same(4),
                        EguiStroke::new(1.5_f32, border),
                        StrokeKind::Inside,
                    );
                }
            }
        }
    }

    fn draw_samples(
        &self,
        painter: &egui::Painter,
        origin: Pos2,
        samples: &[RenderedSample],
        color: Color32,
    ) {
        if samples.is_empty() {
            return;
        }
        if samples.len() == 1 {
            let p = self.world_to_screen(Pos2::new(samples[0].x, samples[0].y), origin);
            painter.circle_filled(p, (samples[0].radius * self.zoom).max(0.8), color);
            return;
        }
        for w in samples.windows(2) {
            let p0 = self.world_to_screen(Pos2::new(w[0].x, w[0].y), origin);
            let p1 = self.world_to_screen(Pos2::new(w[1].x, w[1].y), origin);
            let width = ((w[0].radius + w[1].radius) * self.zoom).max(0.8);
            painter.line_segment([p0, p1], EguiStroke::new(width, color));
        }
    }

    fn draw_floating_ui(&mut self, ctx: &egui::Context, viewport: EguiRect) {
        let dark = self.is_dark();
        let clear_armed = self.clear_armed_until.is_some_and(|t| Instant::now() < t);
        if !clear_armed {
            self.clear_armed_until = None;
        }

        // Top-Left Pill
        Area::new(Id::new("pill_left"))
            .anchor(Align2::LEFT_TOP, Vec2::new(14.0, 12.0))
            .show(ctx, |ui| {
                pill_frame(ctx, dark).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        if icon_button(ui, Icon::Undo, false, dark, "Undo (Ctrl+Z)").clicked() {
                            self.doc.undo();
                            self.render_cache.clear();
                            self.selected_ids.clear();
                            self.dirty_autosave = true;
                        }
                        if icon_button(ui, Icon::Redo, false, dark, "Redo (Ctrl+Y)").clicked() {
                            self.doc.redo();
                            self.render_cache.clear();
                            self.selected_ids.clear();
                            self.dirty_autosave = true;
                        }
                        let (tr_rect, tr_resp) =
                            ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                        if clear_armed {
                            ui.painter().rect_filled(
                                tr_rect,
                                CornerRadius::same(8),
                                Color32::from_rgb(220, 38, 38),
                            );
                            paint_icon(ui.painter(), tr_rect.shrink(6.0), Icon::Trash, Color32::WHITE);
                            ctx.request_repaint_after(Duration::from_millis(120));
                        } else {
                            if tr_resp.hovered() {
                                let hbg = if dark {
                                    Color32::from_rgb(52, 60, 76)
                                } else {
                                    Color32::from_rgb(241, 245, 249)
                                };
                                ui.painter().rect_filled(tr_rect, CornerRadius::same(8), hbg);
                            }
                            let fg = if dark {
                                Color32::from_rgb(215, 222, 235)
                            } else {
                                Color32::from_rgb(45, 55, 72)
                            };
                            paint_icon(ui.painter(), tr_rect.shrink(6.0), Icon::Trash, fg);
                        }
                        if tr_resp
                            .on_hover_text(if clear_armed {
                                "Tap again to clear canvas"
                            } else {
                                "Clear canvas (2-tap safe)"
                            })
                            .clicked()
                        {
                            if clear_armed {
                                self.doc.clear();
                                self.selected_ids.clear();
                                self.clear_armed_until = None;
                                self.dirty_autosave = true;
                                self.show_toast("Canvas cleared (Ctrl+Z to undo)");
                            } else {
                                self.clear_armed_until =
                                    Some(Instant::now() + Duration::from_millis(2500));
                                self.show_toast("Tap Trash again to confirm clear");
                            }
                        }
                        ui.separator();
                        if icon_button(
                            ui,
                            Icon::Paper,
                            self.show_paper_menu,
                            dark,
                            "Paper, theme & stylus settings",
                        )
                        .clicked()
                        {
                            self.show_paper_menu = !self.show_paper_menu;
                        }
                        if chip_button(
                            ui,
                            &format!("{}%", (self.zoom * 100.0).round() as i32),
                            false,
                            dark,
                        )
                        .on_hover_text("Fit all strokes (F)")
                        .clicked()
                        {
                            self.fit_all_to_view(viewport);
                        }
                    });
                });
            });

        // Top-Center Pill
        Area::new(Id::new("pill_center"))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 12.0))
            .show(ctx, |ui| {
                pill_frame(ctx, dark).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for (t, icon, tip) in [
                            (ActiveTool::Pen, Icon::Pen, "Pen (P) — Hold still to snap line/circle"),
                            (ActiveTool::Highlighter, Icon::Highlighter, "Highlighter (H)"),
                            (ActiveTool::Line, Icon::Line, "Straight Line (L) — Shift snaps 15°"),
                            (ActiveTool::Rect, Icon::Rect, "Rectangle (R)"),
                            (ActiveTool::Eraser, Icon::Eraser, "Eraser (E)"),
                            (
                                ActiveTool::Select,
                                Icon::BoxSend,
                                "Select (S) — L→R: Window (Blue) | R→L: Crossing (Green)",
                            ),
                            (ActiveTool::Pan, Icon::Pan, "Pan canvas (Space)"),
                        ] {
                            if icon_button(ui, icon, self.tool == t, dark, tip).clicked() {
                                self.tool = t;
                                if t != ActiveTool::Select {
                                    self.selected_ids.clear();
                                }
                            }
                        }
                        ui.separator();

                        let current_col = self.active_color();
                        for &rgba in PEN_PALETTE {
                            if color_swatch(ui, rgba, current_col == rgba, dark).clicked() {
                                *self.active_color_mut() = rgba;
                                if !self.selected_ids.is_empty() {
                                    let ids = self.selected_ids.clone();
                                    self.doc.recolor_strokes(&ids, rgba);
                                    self.invalidate_cache(&ids);
                                    self.dirty_autosave = true;
                                }
                            }
                        }
                        let mut picker_col = adapt_ink_for_theme(self.active_color(), dark);
                        if ui
                            .color_edit_button_srgba_unmultiplied(&mut picker_col)
                            .changed()
                        {
                            *self.active_color_mut() = picker_col;
                            if !self.selected_ids.is_empty() {
                                let ids = self.selected_ids.clone();
                                self.doc.recolor_strokes(&ids, picker_col);
                                self.invalidate_cache(&ids);
                                self.dirty_autosave = true;
                            }
                        }
                        ui.separator();

                        for (dot_r, w) in [(2.4_f32, 2.0_f32), (4.0, 3.2), (6.2, 5.5)] {
                            if width_dot(ui, dot_r, (self.pen_width - w).abs() < 0.25, dark)
                                .clicked()
                            {
                                self.pen_width = w;
                            }
                        }
                    });
                });
            });

        // Top-Right Pill
        let unsent = self.doc.strokes_since_last_send().len();
        let sel_count = self.selected_ids.len();
        let paired = self.config.auth_token.is_some();
        Area::new(Id::new("pill_right"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-14.0, 12.0))
            .show(ctx, |ui| {
                pill_frame(ctx, dark).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if sel_count > 0 {
                            let (sr, sresp) = ui.allocate_exact_size(
                                Vec2::new(56.0, 28.0),
                                Sense::click(),
                            );
                            let sfill = if sresp.hovered() {
                                Color32::from_rgb(5, 150, 105)
                            } else {
                                Color32::from_rgb(16, 185, 129)
                            };
                            ui.painter().rect_filled(sr, CornerRadius::same(8), sfill);
                            paint_icon(
                                ui.painter(),
                                EguiRect::from_min_size(
                                    Pos2::new(sr.left() + 8.0, sr.top() + 5.0),
                                    Vec2::splat(18.0),
                                ),
                                Icon::Send,
                                Color32::WHITE,
                            );
                            ui.painter().text(
                                Pos2::new(sr.right() - 14.0, sr.center().y),
                                Align2::CENTER_CENTER,
                                format!("{sel_count}"),
                                egui::FontId::proportional(12.5),
                                Color32::WHITE,
                            );
                            if sresp
                                .on_hover_text("Send ONLY selected strokes (Ctrl+Enter)")
                                .clicked()
                            {
                                let picked = self.doc.strokes_by_ids(&self.selected_ids);
                                self.send_strokes(ctx, picked, false);
                            }
                        }

                        let (btn_rect, btn_resp) = ui.allocate_exact_size(
                            Vec2::new(if unsent > 0 { 56.0 } else { 36.0 }, 28.0),
                            Sense::click(),
                        );
                        let fill = if btn_resp.hovered() {
                            Color32::from_rgb(29, 78, 216)
                        } else {
                            Color32::from_rgb(37, 99, 235)
                        };
                        ui.painter()
                            .rect_filled(btn_rect, CornerRadius::same(8), fill);
                        let icon_rect = EguiRect::from_min_size(
                            Pos2::new(btn_rect.left() + 8.0, btn_rect.top() + 5.0),
                            Vec2::splat(18.0),
                        );
                        paint_icon(ui.painter(), icon_rect, Icon::Send, Color32::WHITE);
                        if unsent > 0 {
                            ui.painter().text(
                                Pos2::new(btn_rect.right() - 14.0, btn_rect.center().y),
                                Align2::CENTER_CENTER,
                                format!("{unsent}"),
                                egui::FontId::proportional(12.5),
                                Color32::WHITE,
                            );
                        }
                        if btn_resp
                            .on_hover_text("Send new strokes since last send (Ctrl+Enter)")
                            .clicked()
                        {
                            let delta = self.doc.strokes_since_last_send();
                            self.send_strokes(ctx, delta, true);
                        }

                        let (all_rect, all_resp) =
                            ui.allocate_exact_size(Vec2::new(36.0, 28.0), Sense::click());
                        let all_fill = if all_resp.hovered() {
                            if dark {
                                Color32::from_rgb(51, 65, 85)
                            } else {
                                Color32::from_rgb(226, 232, 240)
                            }
                        } else if dark {
                            Color32::from_rgb(30, 41, 59)
                        } else {
                            Color32::from_rgb(241, 245, 249)
                        };
                        ui.painter()
                            .rect_filled(all_rect, CornerRadius::same(8), all_fill);
                        ui.painter().text(
                            all_rect.center(),
                            Align2::CENTER_CENTER,
                            "All",
                            egui::FontId::proportional(12.0),
                            if dark { Color32::from_rgb(226, 232, 240) } else { Color32::from_rgb(30, 41, 59) },
                        );
                        if all_resp.on_hover_text("Send entire canvas").clicked() {
                            let all = self.doc.strokes().to_vec();
                            self.send_strokes(ctx, all, true);
                        }

                        let dot_color = if paired {
                            Color32::from_rgb(34, 197, 94)
                        } else {
                            Color32::from_rgb(245, 158, 11)
                        };
                        let (dot_rect, dot_resp) =
                            ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                        ui.painter().circle_filled(dot_rect.center(), 5.5, dot_color);
                        if dot_resp
                            .on_hover_text(if paired {
                                "Paired — click for LAN settings"
                            } else {
                                "Not paired — click to connect"
                            })
                            .clicked()
                        {
                            self.show_lan_menu = !self.show_lan_menu;
                        }
                    });
                });
            });

        // Floating Icon-Only Selection Pill positioned neatly ABOVE the selected box!
        if !self.selected_ids.is_empty()
            && self.select_mode == SelectDragMode::None
            && let Some(sel_rect) = self.selection_screen_rect(viewport.min)
        {
            let pill_w = 148.0;
            let x = (sel_rect.center().x - pill_w * 0.5)
                .clamp(viewport.left() + 14.0, (viewport.right() - pill_w - 14.0).max(14.0));
            let above_y = sel_rect.top() - ROTATE_HANDLE_OFFSET - 64.0;
            let y = if above_y >= viewport.top() + 62.0 {
                above_y
            } else {
                (sel_rect.bottom() + 18.0).min((viewport.bottom() - 56.0).max(62.0))
            };

            Area::new(Id::new("selection_bar"))
                .fixed_pos(Pos2::new(x, y))
                .show(ctx, |ui| {
                    pill_frame(ctx, dark).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            let lock_icon = if self.lock_aspect_ratio {
                                Icon::Lock
                            } else {
                                Icon::Unlock
                            };
                            let lock_tip = if self.lock_aspect_ratio {
                                "Aspect ratio LOCKED (tap to unlock, or hold Shift)"
                            } else {
                                "Lock aspect ratio for scaling (or hold Shift)"
                            };
                            if icon_button(ui, lock_icon, self.lock_aspect_ratio, dark, lock_tip)
                                .clicked()
                            {
                                self.lock_aspect_ratio = !self.lock_aspect_ratio;
                            }
                            if icon_button(ui, Icon::Duplicate, false, dark, "Duplicate (Ctrl+D)")
                                .clicked()
                            {
                                let ids = self.selected_ids.clone();
                                self.selected_ids = self.doc.duplicate_strokes(&ids, 24.0, 24.0);
                                self.dirty_autosave = true;
                                self.show_toast("Duplicated");
                            }
                            if icon_button(ui, Icon::FlipH, false, dark, "Mirror horizontally")
                                .clicked()
                                && let Some(b) = self.selection_bounds()
                            {
                                let ids = self.selected_ids.clone();
                                self.doc.flip_strokes_horizontal(&ids, b.x + b.width * 0.5);
                                self.invalidate_cache(&ids);
                                self.dirty_autosave = true;
                            }
                            if icon_button(ui, Icon::Trash, false, dark, "Delete selected (Del)")
                                .clicked()
                            {
                                let ids = std::mem::take(&mut self.selected_ids);
                                let n = self.doc.delete_strokes(&ids);
                                self.invalidate_cache(&ids);
                                self.dirty_autosave = true;
                                self.show_toast(format!("Deleted {n} stroke(s)"));
                            }
                        });
                    });
                });
        }

        // Paper Popover
        if self.show_paper_menu {
            Area::new(Id::new("paper_popover"))
                .order(egui::Order::Foreground)
                .interactable(true)
                .anchor(Align2::LEFT_TOP, Vec2::new(14.0, 56.0))
                .default_width(260.0)
                .show(ctx, |ui| {
                    pill_frame(ctx, dark).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                for (s, lbl) in [
                                    (PaperStyle::Blank, "Blank"),
                                    (PaperStyle::Ruled, "Ruled"),
                                    (PaperStyle::Grid, "Grid"),
                                    (PaperStyle::DotGrid, "Dots"),
                                ] {
                                    if chip_button(ui, lbl, self.paper_style == s, dark).clicked() {
                                        self.paper_style = s;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if chip_button(ui, "Infinite", self.canvas_mode == CanvasMode::Infinite, dark).clicked() {
                                    self.canvas_mode = CanvasMode::Infinite;
                                }
                                if chip_button(ui, "A4", self.canvas_mode == CanvasMode::A4, dark).clicked() {
                                    self.canvas_mode = CanvasMode::A4;
                                }
                                ui.separator();
                                for (t, lbl) in [
                                    (PaperTheme::White, "White"),
                                    (PaperTheme::WarmCream, "Cream"),
                                    (PaperTheme::DarkSlate, "Dark"),
                                ] {
                                    if chip_button(ui, lbl, self.paper_theme == t, dark).clicked() {
                                        self.paper_theme = t;
                                        self.render_cache.clear();
                                        ctx.set_visuals(if t == PaperTheme::DarkSlate {
                                            egui::Visuals::dark()
                                        } else {
                                            egui::Visuals::light()
                                        });
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.checkbox(&mut self.pen_only_draw, "Pen-only draw (1-finger pans)");
                        });
                    });
                });
        }

        // LAN Popover
        if self.show_lan_menu {
            Area::new(Id::new("lan_popover"))
                .order(egui::Order::Foreground)
                .interactable(true)
                .anchor(Align2::RIGHT_TOP, Vec2::new(-14.0, 56.0))
                .default_width(250.0)
                .show(ctx, |ui| {
                    pill_frame(ctx, dark).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Discover").clicked() {
                                    self.trigger_discover(ctx);
                                }
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.host_input)
                                        .desired_width(145.0)
                                        .hint_text("192.168.x.x:47821"),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.pin_input)
                                        .desired_width(85.0)
                                        .hint_text("6-digit PIN"),
                                );
                                if ui.button("Pair").clicked() {
                                    self.trigger_pair(ctx);
                                }
                            });
                        });
                    });
                });
        }

        // Auto-fading bottom toast
        if let Some((msg, until)) = &self.toast {
            if Instant::now() < *until {
                Area::new(Id::new("toast"))
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -14.0))
                    .show(ctx, |ui| {
                        pill_frame(ctx, dark).show(ui, |ui| {
                            ui.label(egui::RichText::new(msg).size(12.5));
                        });
                    });
                ctx.request_repaint_after(Duration::from_millis(120));
            } else {
                self.toast = None;
            }
        }
    }
}

impl eframe::App for SurfaceApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        win_stylus::install_hook_once();
        self.poll_net_events();

        let mut do_fit = false;
        if !ctx.wants_keyboard_input() {
            let mut do_delete = false;
            let mut do_dup = false;
            let mut do_undo = false;
            let mut do_redo = false;
            let mut do_select_all = false;
            let mut do_quick_send = false;
            ctx.input(|i| {
                if i.modifiers.ctrl && i.key_pressed(egui::Key::Z) {
                    do_undo = true;
                } else if i.modifiers.ctrl && i.key_pressed(egui::Key::Y) {
                    do_redo = true;
                } else if i.modifiers.ctrl && i.key_pressed(egui::Key::D) {
                    do_dup = true;
                } else if i.modifiers.ctrl && i.key_pressed(egui::Key::A) {
                    do_select_all = true;
                } else if i.modifiers.ctrl && i.key_pressed(egui::Key::Enter) {
                    do_quick_send = true;
                } else if i.key_pressed(egui::Key::F) {
                    do_fit = true;
                } else if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                    do_delete = true;
                } else if i.key_pressed(egui::Key::Escape) {
                    self.selected_ids.clear();
                } else if i.key_pressed(egui::Key::P) {
                    self.tool = ActiveTool::Pen;
                    self.selected_ids.clear();
                } else if i.key_pressed(egui::Key::H) {
                    self.tool = ActiveTool::Highlighter;
                    self.selected_ids.clear();
                } else if i.key_pressed(egui::Key::L) {
                    self.tool = ActiveTool::Line;
                    self.selected_ids.clear();
                } else if i.key_pressed(egui::Key::R) {
                    self.tool = ActiveTool::Rect;
                    self.selected_ids.clear();
                } else if i.key_pressed(egui::Key::E) {
                    self.tool = ActiveTool::Eraser;
                    self.selected_ids.clear();
                } else if i.key_pressed(egui::Key::S) {
                    self.tool = ActiveTool::Select;
                }
            });

            if do_undo {
                self.doc.undo();
                self.render_cache.clear();
                self.selected_ids.clear();
                self.dirty_autosave = true;
            }
            if do_redo {
                self.doc.redo();
                self.render_cache.clear();
                self.selected_ids.clear();
                self.dirty_autosave = true;
            }
            if do_select_all {
                self.tool = ActiveTool::Select;
                self.selected_ids = self.doc.strokes().iter().map(|s| s.id).collect();
            }
            if do_delete && !self.selected_ids.is_empty() {
                let ids = std::mem::take(&mut self.selected_ids);
                let n = self.doc.delete_strokes(&ids);
                self.invalidate_cache(&ids);
                self.dirty_autosave = true;
                self.show_toast(format!("Deleted {n} stroke(s)"));
            }
            if do_dup && !self.selected_ids.is_empty() {
                let ids = self.selected_ids.clone();
                self.selected_ids = self.doc.duplicate_strokes(&ids, 24.0, 24.0);
                self.dirty_autosave = true;
                self.show_toast("Duplicated");
            }
            if do_quick_send {
                if !self.selected_ids.is_empty() {
                    let picked = self.doc.strokes_by_ids(&self.selected_ids);
                    self.send_strokes(ctx, picked, false);
                } else {
                    let delta = self.doc.strokes_since_last_send();
                    self.send_strokes(ctx, delta, true);
                }
            }
        }

        let space_pan = !ctx.wants_keyboard_input() && ctx.input(|i| i.key_down(egui::Key::Space));
        let shift_down = ctx.input(|i| i.modifiers.shift);
        let mut canvas_viewport = EguiRect::NOTHING;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                canvas_viewport = rect;
                if do_fit {
                    self.fit_all_to_view(rect);
                }

                let resp = ui.allocate_rect(rect, Sense::click_and_drag());
                let painter = ui.painter_at(rect);

                let gest = self.touch.process(ctx, rect, self.pen_only_draw);
                if gest.pan_delta.length_sq() > 0.0 {
                    self.pan += gest.pan_delta;
                }
                if (gest.zoom_factor - 1.0).abs() > 0.0005
                    && let Some(center) = gest.zoom_center
                {
                    self.apply_zoom(gest.zoom_factor, center, rect.min);
                }
                if gest.undo {
                    self.doc.undo();
                    self.render_cache.clear();
                    self.show_toast("Undo");
                }
                if gest.redo {
                    self.doc.redo();
                    self.render_cache.clear();
                    self.show_toast("Redo");
                }

                self.draw_paper_background(&painter, rect);

                if resp.dragged_by(egui::PointerButton::Middle)
                    || ((self.tool == ActiveTool::Pan || space_pan)
                        && resp.dragged_by(egui::PointerButton::Primary))
                {
                    self.pan += resp.drag_delta();
                }

                let block_for_touch = (self.pen_only_draw && self.touch.is_touch_active() && !win_stylus::is_pen_recent()) || space_pan;
                if !block_for_touch {
                    let effective_tool = if win_stylus::is_eraser_active() {
                        ActiveTool::Eraser
                    } else if win_stylus::is_barrel_active() {
                        ActiveTool::Select
                    } else {
                        self.tool
                    };
                    match effective_tool {
                        ActiveTool::Pen | ActiveTool::Highlighter => {
                            let primary_down = ctx.input(|i| i.pointer.primary_down());

                            // Start immediately on pen-down (zero drag-threshold delay)
                            if self.active_stroke.is_none()
                                && resp.is_pointer_button_down_on()
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let w = self.screen_to_world(pos, rect.min);
                                self.active_filter = OneEuroFilter::default();
                                self.stroke_start = Instant::now();
                                self.last_pen_move_pos = Some(pos);
                                self.last_pen_move_time = Instant::now();
                                self.snapped_current = false;
                                let pt = self.active_filter.filter_point(StrokePoint {
                                    x: w.x,
                                    y: w.y,
                                    pressure: win_stylus::current_pressure(),
                                    dt_ms: 0,
                                });
                                let kind = if self.tool == ActiveTool::Highlighter {
                                    ToolKind::Highlighter
                                } else {
                                    ToolKind::Pen
                                };
                                let width = if kind == ToolKind::Highlighter {
                                    self.pen_width * 4.5
                                } else {
                                    self.pen_width
                                };
                                self.active_stroke = Some(Stroke {
                                    id: self.doc.alloc_id(),
                                    tool: kind,
                                    color: self.active_color(),
                                    base_width: width,
                                    points: vec![pt],
                                });
                                ctx.request_repaint();
                            }

                            // Drain all intermediate pointer/touch samples from this frame
                            if primary_down && self.active_stroke.is_some() {
                                let mut samples: Vec<Pos2> = ctx.input(|i| {
                                    i.events
                                        .iter()
                                        .filter_map(|ev| match ev {
                                            egui::Event::PointerMoved(p) => Some(*p),
                                            egui::Event::Touch {
                                                phase: egui::TouchPhase::Move,
                                                pos,
                                                ..
                                            } => Some(*pos),
                                            _ => None,
                                        })
                                        .collect()
                                });
                                if samples.is_empty()
                                    && let Some(pos) = resp.interact_pointer_pos()
                                {
                                    samples.push(pos);
                                }

                                let mut any_far_move = false;
                                for pos in samples {
                                    if self
                                        .last_pen_move_pos
                                        .map_or(true, |prev| prev.distance(pos) > 4.0)
                                    {
                                        self.last_pen_move_pos = Some(pos);
                                        self.last_pen_move_time = Instant::now();
                                        any_far_move = true;
                                    }
                                    if !self.snapped_current {
                                        let w = self.screen_to_world(pos, rect.min);
                                        let too_close = self
                                            .active_stroke
                                            .as_ref()
                                            .and_then(|s| s.points.last())
                                            .is_some_and(|last| {
                                                let dx = w.x - last.x;
                                                let dy = w.y - last.y;
                                                (dx * dx + dy * dy) < (0.75 / self.zoom).powi(2)
                                            });
                                        if !too_close {
                                            let dt_ms =
                                                self.stroke_start.elapsed().as_millis() as u32;
                                            let pt =
                                                self.active_filter.filter_point(StrokePoint {
                                                    x: w.x,
                                                    y: w.y,
                                                    pressure: win_stylus::current_pressure(),
                                                    dt_ms,
                                                });
                                            if let Some(stroke) = self.active_stroke.as_mut() {
                                                stroke.points.push(pt);
                                            }
                                        }
                                    }
                                }

                                if !any_far_move
                                    && self.tool == ActiveTool::Pen
                                    && !self.snapped_current
                                    && self.last_pen_move_time.elapsed()
                                        >= Duration::from_millis(450)
                                {
                                    let snapped = self
                                        .active_stroke
                                        .as_ref()
                                        .and_then(|s| try_snap_shape(&s.points));
                                    if let Some((label, new_pts)) = snapped {
                                        if let Some(stroke) = self.active_stroke.as_mut() {
                                            stroke.points = new_pts;
                                        }
                                        self.snapped_current = true;
                                        self.show_toast(label);
                                    }
                                }
                                ctx.request_repaint();
                            }

                            // Finish stroke immediately on pen-up
                            if !primary_down && let Some(stroke) = self.active_stroke.take() {
                                let mut erased = false;
                                if self.tool == ActiveTool::Pen
                                    && !self.snapped_current
                                    && is_scratch_out_gesture(&stroke.points)
                                    && let Some(b) = stroke_bounds(&stroke)
                                {
                                    let n = self.doc.erase_in_rect(b);
                                    if n > 0 {
                                        erased = true;
                                        self.dirty_autosave = true;
                                        self.show_toast(format!("Scratch-out erased {n}"));
                                    }
                                }
                                if !erased {
                                    if let Some(entry) = self.build_cache_entry(&stroke) {
                                        self.render_cache.insert(stroke.id, entry);
                                    }
                                    self.doc.add_stroke(stroke);
                                    self.dirty_autosave = true;
                                }
                            }
                        }
                        ActiveTool::Line | ActiveTool::Rect => {
                            if resp.drag_started_by(egui::PointerButton::Primary)
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let w = self.screen_to_world(pos, rect.min);
                                self.shape_start = Some(w);
                                self.shape_end = Some(w);
                            }
                            if resp.dragged_by(egui::PointerButton::Primary)
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let w = self.screen_to_world(pos, rect.min);
                                let end = if self.tool == ActiveTool::Line {
                                    self.shape_start.map_or(w, |a| Self::snap_line(a, w, shift_down))
                                } else {
                                    w
                                };
                                self.shape_end = Some(end);
                            }
                            if resp.drag_stopped_by(egui::PointerButton::Primary)
                                && let (Some(a), Some(b)) =
                                    (self.shape_start.take(), self.shape_end.take())
                            {
                                let pts = if self.tool == ActiveTool::Line {
                                    vec![
                                        StrokePoint { x: a.x, y: a.y, pressure: 0.7, dt_ms: 0 },
                                        StrokePoint { x: b.x, y: b.y, pressure: 0.7, dt_ms: 16 },
                                    ]
                                } else {
                                    vec![
                                        StrokePoint { x: a.x, y: a.y, pressure: 0.7, dt_ms: 0 },
                                        StrokePoint { x: b.x, y: a.y, pressure: 0.7, dt_ms: 8 },
                                        StrokePoint { x: b.x, y: b.y, pressure: 0.7, dt_ms: 16 },
                                        StrokePoint { x: a.x, y: b.y, pressure: 0.7, dt_ms: 24 },
                                        StrokePoint { x: a.x, y: a.y, pressure: 0.7, dt_ms: 32 },
                                    ]
                                };
                                let stroke = Stroke {
                                    id: self.doc.alloc_id(),
                                    tool: ToolKind::Pen,
                                    color: self.pen_color,
                                    base_width: self.pen_width,
                                    points: pts,
                                };
                                if let Some(entry) = self.build_cache_entry(&stroke) {
                                    self.render_cache.insert(stroke.id, entry);
                                }
                                self.doc.add_stroke(stroke);
                                self.dirty_autosave = true;
                            }
                        }
                        ActiveTool::Eraser => {
                            if resp.dragged_by(egui::PointerButton::Primary)
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let w = self.screen_to_world(pos, rect.min);
                                if self.doc.erase_at(w.x, w.y, 14.0 / self.zoom) > 0 {
                                    self.dirty_autosave = true;
                                }
                            }
                            if let Some(pos) = resp.hover_pos() {
                                painter.circle_stroke(
                                    pos,
                                    14.0,
                                    EguiStroke::new(1.2_f32, Color32::from_rgb(220, 38, 38)),
                                );
                            }
                        }
                        ActiveTool::Select => {
                            if let Some(pos) = resp.hover_pos() {
                                if self.hit_test_rotate_handle(pos, rect.min) {
                                    ctx.set_cursor_icon(CursorIcon::Grab);
                                } else if let Some(h) = self.hit_test_resize_handle(pos, rect.min) {
                                    ctx.set_cursor_icon(h.cursor());
                                } else if let Some(b) = self.selection_bounds() {
                                    let w = self.screen_to_world(pos, rect.min);
                                    if w.x >= b.x
                                        && w.x <= b.x + b.width
                                        && w.y >= b.y
                                        && w.y <= b.y + b.height
                                    {
                                        ctx.set_cursor_icon(CursorIcon::Grab);
                                    }
                                }
                            }

                            if resp.clicked_by(egui::PointerButton::Primary)
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let w = self.screen_to_world(pos, rect.min);
                                let inside = self.selection_bounds().is_some_and(|b| {
                                    w.x >= b.x
                                        && w.x <= b.x + b.width
                                        && w.y >= b.y
                                        && w.y <= b.y + b.height
                                });
                                if !inside && !self.hit_test_rotate_handle(pos, rect.min) {
                                    self.selected_ids.clear();
                                }
                            }

                            if resp.drag_started_by(egui::PointerButton::Primary)
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let w = self.screen_to_world(pos, rect.min);
                                let mut mode = SelectDragMode::Marquee;
                                if self.hit_test_rotate_handle(pos, rect.min)
                                    && let Some(b) = self.selection_bounds()
                                {
                                    mode = SelectDragMode::Rotate;
                                    self.doc.snapshot_undo();
                                    let c = Pos2::new(b.x + b.width * 0.5, b.y + b.height * 0.5);
                                    self.rotate_center = c;
                                    self.rotate_start_angle = (w.y - c.y).atan2(w.x - c.x);
                                    self.rotate_applied_rad = 0.0;
                                } else if let Some(h) = self.hit_test_resize_handle(pos, rect.min) {
                                    mode = SelectDragMode::Scale(h);
                                    self.doc.snapshot_undo();
                                } else if let Some(b) = self.selection_bounds()
                                    && w.x >= b.x
                                    && w.x <= b.x + b.width
                                    && w.y >= b.y
                                    && w.y <= b.y + b.height
                                {
                                    mode = SelectDragMode::Move;
                                    self.doc.snapshot_undo();
                                }
                                self.select_mode = mode;
                                self.last_drag_world = Some(w);
                                if mode == SelectDragMode::Marquee {
                                    self.select_start = Some(w);
                                    self.select_current = Some(w);
                                }
                            }

                            if resp.dragged_by(egui::PointerButton::Primary)
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let w = self.screen_to_world(pos, rect.min);
                                match self.select_mode {
                                    SelectDragMode::Marquee => {
                                        self.select_current = Some(w);
                                    }
                                    SelectDragMode::Move => {
                                        if let Some(prev) = self.last_drag_world {
                                            let ids = self.selected_ids.clone();
                                            self.doc.translate_strokes_live(
                                                &ids,
                                                w.x - prev.x,
                                                w.y - prev.y,
                                            );
                                            self.invalidate_cache(&ids);
                                            self.dirty_autosave = true;
                                        }
                                        self.last_drag_world = Some(w);
                                    }
                                    SelectDragMode::Scale(handle) => {
                                        self.apply_handle_scale(
                                            handle,
                                            w,
                                            self.lock_aspect_ratio || shift_down,
                                        );
                                    }
                                    SelectDragMode::Rotate => {
                                        ctx.set_cursor_icon(CursorIcon::Grabbing);
                                        let c = self.rotate_center;
                                        let cur = (w.y - c.y).atan2(w.x - c.x);
                                        let mut total = cur - self.rotate_start_angle;
                                        if shift_down {
                                            let step = std::f32::consts::PI / 12.0; // 15 deg
                                            total = (total / step).round() * step;
                                        }
                                        let delta = total - self.rotate_applied_rad;
                                        if delta.abs() > 1e-4 {
                                            let ids = self.selected_ids.clone();
                                            self.doc.rotate_strokes_live(&ids, c.x, c.y, delta);
                                            self.invalidate_cache(&ids);
                                            self.rotate_applied_rad = total;
                                            self.dirty_autosave = true;
                                        }
                                    }
                                    SelectDragMode::None => {}
                                }
                            }

                            if resp.drag_stopped_by(egui::PointerButton::Primary) {
                                if self.select_mode == SelectDragMode::Marquee
                                    && let (Some(a), Some(b)) =
                                        (self.select_start.take(), self.select_current.take())
                                {
                                    let sel = Rect {
                                        x: a.x.min(b.x),
                                        y: a.y.min(b.y),
                                        width: (a.x - b.x).abs(),
                                        height: (a.y - b.y).abs(),
                                    };
                                    let hits = if b.x >= a.x {
                                        self.doc.strokes_window_select(sel)
                                    } else {
                                        self.doc.strokes_crossing_select(sel)
                                    };
                                    if shift_down {
                                        for s in hits {
                                            if !self.selected_ids.contains(&s.id) {
                                                self.selected_ids.push(s.id);
                                            }
                                        }
                                    } else {
                                        self.selected_ids =
                                            hits.into_iter().map(|s| s.id).collect();
                                    }
                                }
                                self.select_mode = SelectDragMode::None;
                                self.last_drag_world = None;
                            }
                        }
                        ActiveTool::Pan => {}
                    }
                }

                // Viewport culling + cached spline rendering
                let vis_min = self.screen_to_world(rect.min, rect.min);
                let vis_max = self.screen_to_world(rect.max, rect.min);
                let visible_world = Rect {
                    x: vis_min.x - 32.0,
                    y: vis_min.y - 32.0,
                    width: (vis_max.x - vis_min.x) + 64.0,
                    height: (vis_max.y - vis_min.y) + 64.0,
                };

                for stroke in self.doc.strokes() {
                    if !self.render_cache.contains_key(&stroke.id)
                        && let Some(entry) = self.build_cache_entry(stroke)
                    {
                        self.render_cache.insert(stroke.id, entry);
                    }
                    if let Some(cached) = self.render_cache.get(&stroke.id)
                        && rects_intersect(cached.bounds, visible_world)
                    {
                        self.draw_samples(&painter, rect.min, &cached.samples, cached.color);
                    }
                }

                if let Some(active) = &self.active_stroke
                    && let Some(tmp) = self.build_cache_entry(active)
                {
                    self.draw_samples(&painter, rect.min, &tmp.samples, tmp.color);
                }

                if let (Some(a), Some(b)) = (self.shape_start, self.shape_end) {
                    let sa = self.world_to_screen(a, rect.min);
                    let sb = self.world_to_screen(b, rect.min);
                    let col = self.display_color(self.pen_color, ToolKind::Pen);
                    if self.tool == ActiveTool::Line {
                        painter.line_segment([sa, sb], EguiStroke::new(self.pen_width * self.zoom, col));
                    } else {
                        painter.rect_stroke(
                            EguiRect::from_two_pos(sa, sb),
                            CornerRadius::ZERO,
                            EguiStroke::new(self.pen_width * self.zoom, col),
                            StrokeKind::Inside,
                        );
                    }
                }

                // SolidWorks Directional Marquee Box
                if let (Some(a), Some(b)) = (self.select_start, self.select_current) {
                    let sa = self.world_to_screen(a, rect.min);
                    let sb = self.world_to_screen(b, rect.min);
                    let sel_rect = EguiRect::from_two_pos(sa, sb);
                    let (fill, stroke_col) = if b.x >= a.x {
                        (
                            Color32::from_rgba_unmultiplied(37, 99, 235, 30),
                            Color32::from_rgb(37, 99, 235),
                        )
                    } else {
                        (
                            Color32::from_rgba_unmultiplied(22, 163, 74, 30),
                            Color32::from_rgb(22, 163, 74),
                        )
                    };
                    painter.rect_filled(sel_rect, CornerRadius::ZERO, fill);
                    painter.rect_stroke(
                        sel_rect,
                        CornerRadius::ZERO,
                        EguiStroke::new(1.8_f32, stroke_col),
                        StrokeKind::Inside,
                    );
                }

                // Active selection box + 8 resize handles + top rotation stem & handle
                if let Some(b) = self.selection_bounds() {
                    let tl = self.world_to_screen(Pos2::new(b.x, b.y), rect.min);
                    let br = self.world_to_screen(Pos2::new(b.x + b.width, b.y + b.height), rect.min);
                    let sel_rect = EguiRect::from_two_pos(tl, br);
                    let emerald = Color32::from_rgb(16, 185, 129);

                    painter.rect_filled(
                        sel_rect,
                        CornerRadius::same(4),
                        Color32::from_rgba_unmultiplied(16, 185, 129, 16),
                    );
                    painter.rect_stroke(
                        sel_rect,
                        CornerRadius::same(4),
                        EguiStroke::new(1.5_f32, emerald),
                        StrokeKind::Inside,
                    );

                    // Top stem + circular rotation handle
                    let top_mid = Pos2::new(sel_rect.center().x, sel_rect.top());
                    let rot_pos = Pos2::new(sel_rect.center().x, sel_rect.top() - ROTATE_HANDLE_OFFSET);
                    painter.line_segment([top_mid, rot_pos], EguiStroke::new(1.5_f32, emerald));
                    painter.circle_filled(rot_pos, 7.5, emerald);
                    painter.circle_stroke(rot_pos, 7.5, EguiStroke::new(1.5_f32, Color32::WHITE));

                    for h in ResizeHandle::ALL {
                        let center = h.screen_pos(sel_rect);
                        let handle_rect = EguiRect::from_center_size(center, Vec2::splat(14.0));
                        painter.rect_filled(handle_rect, CornerRadius::same(3), emerald);
                        painter.rect_stroke(
                            handle_rect,
                            CornerRadius::same(3),
                            EguiStroke::new(1.5_f32, Color32::WHITE),
                            StrokeKind::Inside,
                        );
                    }

                    // Live CAD readout while rotating or scaling
                    match self.select_mode {
                        SelectDragMode::Rotate => {
                            let deg = (self.rotate_applied_rad.to_degrees().round() as i32).rem_euclid(360);
                            painter.text(
                                Pos2::new(rot_pos.x + 22.0, rot_pos.y),
                                Align2::LEFT_CENTER,
                                format!("{deg}°"),
                                egui::FontId::proportional(13.0),
                                emerald,
                            );
                        }
                        SelectDragMode::Scale(_) => {
                            let lock_tag = if self.lock_aspect_ratio || shift_down { " 🔒" } else { "" };
                            painter.text(
                                Pos2::new(sel_rect.center().x, sel_rect.bottom() + 16.0),
                                Align2::CENTER_TOP,
                                format!("{} × {}{}", b.width.round() as i32, b.height.round() as i32, lock_tag),
                                egui::FontId::proportional(12.5),
                                emerald,
                            );
                        }
                        _ => {}
                    }
                }

                if let Some(until) = self.ack_flash_until {
                    if Instant::now() < until {
                        painter.rect_stroke(
                            rect,
                            CornerRadius::ZERO,
                            EguiStroke::new(6.0_f32, Color32::from_rgb(34, 197, 94)),
                            StrokeKind::Inside,
                        );
                        ctx.request_repaint_after(Duration::from_millis(50));
                    } else {
                        self.ack_flash_until = None;
                    }
                }
            });

        self.draw_floating_ui(ctx, canvas_viewport);

        if self.dirty_autosave
            && self.active_stroke.is_none()
            && self.select_mode == SelectDragMode::None
        {
            save_strokes_autosave(self.doc.strokes());
            self.dirty_autosave = false;
        }
    }
}
