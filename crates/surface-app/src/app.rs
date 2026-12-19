use crate::config::ClientConfig;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect as EguiRect, Sense, Stroke as EguiStroke, StrokeKind, Vec2};
use ink_engine::{
    canvas::InkDocument,
    filter::OneEuroFilter,
    gesture::{DoubleTapDetector, is_scratch_out_gesture, stroke_bounds},
    spline::interpolate_stroke,
};
use ink_protocol::{CanvasMode, Message, PaperStyle, Rect, Stroke, StrokePoint, ToolKind};
use std::net::SocketAddr;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTool {
    Pen,
    Highlighter,
    Eraser,
    BoxSelect,
    Pan,
}

enum NetEvent {
    Discovered(Result<Vec<(SocketAddr, String)>, String>),
    Paired(Result<(SocketAddr, String), String>),
    Sent(Result<u64, String>),
}

pub struct SurfaceApp {
    doc: InkDocument,
    tool: ActiveTool,
    canvas_mode: CanvasMode,
    paper_style: PaperStyle,
    pen_color: [u8; 4],
    pen_width: f32,
    pan: Vec2,

    // Active stroke state
    active_stroke: Option<Stroke>,
    active_filter: OneEuroFilter,
    stroke_start: Instant,
    double_tap: DoubleTapDetector,
    epoch: Instant,

    // Box selection state (world coords)
    select_start: Option<Pos2>,
    select_current: Option<Pos2>,

    // Networking & UI feedback
    config: ClientConfig,
    host_input: String,
    pin_input: String,
    status_text: String,
    ack_flash_until: Option<Instant>,
    next_req_id: u64,
    tx: Sender<NetEvent>,
    rx: Receiver<NetEvent>,
}

impl SurfaceApp {
    pub fn new() -> Self {
        let config = ClientConfig::load();
        let host_input = config.host_addr.map(|a| a.to_string()).unwrap_or_default();
        let status_text = if config.auth_token.is_some() {
            "Paired & ready".into()
        } else {
            "Click Discover, then enter 6-digit PIN from Ubuntu".into()
        };
        let (tx, rx) = mpsc::channel();

        Self {
            doc: InkDocument::new(),
            tool: ActiveTool::Pen,
            canvas_mode: CanvasMode::Infinite,
            paper_style: PaperStyle::Grid,
            pen_color: [20, 24, 38, 255],
            pen_width: 3.2,
            pan: Vec2::ZERO,
            active_stroke: None,
            active_filter: OneEuroFilter::default(),
            stroke_start: Instant::now(),
            double_tap: DoubleTapDetector::default(),
            epoch: Instant::now(),
            select_start: None,
            select_current: None,
            config,
            host_input,
            pin_input: String::new(),
            status_text,
            ack_flash_until: None,
            next_req_id: 1,
            tx,
            rx,
        }
    }

    fn screen_to_world(&self, pos: Pos2, origin: Pos2) -> Pos2 {
        Pos2::new(pos.x - origin.x - self.pan.x, pos.y - origin.y - self.pan.y)
    }

    fn world_to_screen(&self, pos: Pos2, origin: Pos2) -> Pos2 {
        Pos2::new(pos.x + origin.x + self.pan.x, pos.y + origin.y + self.pan.y)
    }

    fn trigger_discover(&mut self, ctx: &egui::Context) {
        self.status_text = "Searching LAN for Ubuntu host...".into();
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
            self.status_text = "Invalid host address (expected IP:47821)".into();
            return;
        };
        let pin = self.pin_input.trim().to_string();
        if pin.len() != 6 {
            self.status_text = "Enter the 6-digit PIN shown on Ubuntu".into();
            return;
        }
        self.status_text = format!("Pairing with {addr}...");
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
            self.status_text = "Nothing to send".into();
            return;
        }
        let (Some(addr), Some(token)) = (self.config.host_addr, self.config.auth_token.clone())
        else {
            self.status_text = "Pair with your Ubuntu laptop first".into();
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
        self.status_text = format!("Sending {} stroke(s)...", strokes.len());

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
                        self.status_text = format!("Found {name} ({addr})");
                    } else {
                        self.status_text = "No Ubuntu daemon found on LAN".into();
                    }
                }
                NetEvent::Discovered(Err(e)) => self.status_text = format!("Discovery error: {e}"),
                NetEvent::Paired(Ok((addr, token))) => {
                    self.config.host_addr = Some(addr);
                    self.config.auth_token = Some(token);
                    self.config.save();
                    self.pin_input.clear();
                    self.status_text = format!("Paired with {addr} ✓");
                }
                NetEvent::Paired(Err(e)) => self.status_text = format!("Pair failed: {e}"),
                NetEvent::Sent(Ok(_)) => {
                    self.status_text = "Copied to Ubuntu clipboard ✓ (Ctrl+V)".into();
                    self.ack_flash_until = Some(Instant::now() + Duration::from_millis(650));
                }
                NetEvent::Sent(Err(e)) => self.status_text = format!("Send failed: {e}"),
            }
        }
    }

    fn draw_paper_background(&self, painter: &egui::Painter, rect: EguiRect) {
        painter.rect_filled(rect, CornerRadius::ZERO, Color32::WHITE);

        let guide_color = Color32::from_rgb(225, 232, 240);
        let step = 28.0;
        let ox = (self.pan.x % step + step) % step;
        let oy = (self.pan.y % step + step) % step;

        match self.paper_style {
            PaperStyle::Blank => {}
            PaperStyle::Ruled => {
                let mut y = rect.top() + oy;
                while y < rect.bottom() {
                    painter.line_segment(
                        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                        EguiStroke::new(1.0_f32, guide_color),
                    );
                    y += step;
                }
            }
            PaperStyle::Grid => {
                let mut x = rect.left() + ox;
                while x < rect.right() {
                    painter.line_segment(
                        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                        EguiStroke::new(1.0_f32, guide_color),
                    );
                    x += step;
                }
                let mut y = rect.top() + oy;
                while y < rect.bottom() {
                    painter.line_segment(
                        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                        EguiStroke::new(1.0_f32, guide_color),
                    );
                    y += step;
                }
            }
            PaperStyle::DotGrid => {
                let mut y = rect.top() + oy;
                while y < rect.bottom() {
                    let mut x = rect.left() + ox;
                    while x < rect.right() {
                        painter.circle_filled(Pos2::new(x, y), 1.3, Color32::from_rgb(195, 205, 218));
                        x += step;
                    }
                    y += step;
                }
            }
        }

        if self.canvas_mode == CanvasMode::A4 {
            let a4_w = 794.0;
            let a4_h = 1123.0;
            let page = EguiRect::from_min_size(
                self.world_to_screen(Pos2::new(40.0, 20.0), rect.min),
                Vec2::new(a4_w, a4_h),
            );
            painter.rect_stroke(
                page,
                CornerRadius::ZERO,
                EguiStroke::new(1.5_f32, Color32::from_rgb(180, 190, 205)),
                StrokeKind::Inside,
            );
        }
    }

    fn draw_stroke(&self, painter: &egui::Painter, origin: Pos2, stroke: &Stroke) {
        let samples = interpolate_stroke(&stroke.points, stroke.base_width, 3);
        if samples.is_empty() {
            return;
        }
        let [r, g, b, a] = stroke.color;
        let alpha = match stroke.tool {
            ToolKind::Pen => a,
            ToolKind::Highlighter => a.min(96),
        };
        let color = Color32::from_rgba_unmultiplied(r, g, b, alpha);

        if samples.len() == 1 {
            let p = self.world_to_screen(Pos2::new(samples[0].x, samples[0].y), origin);
            painter.circle_filled(p, samples[0].radius, color);
            return;
        }

        for w in samples.windows(2) {
            let p0 = self.world_to_screen(Pos2::new(w[0].x, w[0].y), origin);
            let p1 = self.world_to_screen(Pos2::new(w[1].x, w[1].y), origin);
            painter.line_segment([p0, p1], EguiStroke::new(w[0].radius + w[1].radius, color));
        }
    }
}

impl eframe::App for SurfaceApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_net_events();

        // Keyboard shortcuts
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
            self.doc.undo();
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Y)) {
            self.doc.redo();
        }

        // Top compact toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.tool, ActiveTool::Pen, "Pen");
                ui.selectable_value(&mut self.tool, ActiveTool::Highlighter, "Highlight");
                ui.selectable_value(&mut self.tool, ActiveTool::Eraser, "Eraser");
                ui.selectable_value(&mut self.tool, ActiveTool::BoxSelect, "Box Send");
                ui.selectable_value(&mut self.tool, ActiveTool::Pan, "Pan");
                ui.separator();

                for (label, rgba) in [
                    ("Ink", [20, 24, 38, 255]),
                    ("Blue", [25, 90, 210, 255]),
                    ("Red", [200, 40, 40, 255]),
                    ("Green", [25, 145, 75, 255]),
                ] {
                    if ui.selectable_label(self.pen_color == rgba, label).clicked() {
                        self.pen_color = rgba;
                    }
                }
                ui.add(egui::Slider::new(&mut self.pen_width, 1.5..=10.0).text("W"));
                ui.separator();

                egui::ComboBox::from_id_salt("paper_style")
                    .selected_text(format!("{:?}", self.paper_style))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.paper_style, PaperStyle::Blank, "Blank");
                        ui.selectable_value(&mut self.paper_style, PaperStyle::Ruled, "Ruled");
                        ui.selectable_value(&mut self.paper_style, PaperStyle::Grid, "Grid");
                        ui.selectable_value(&mut self.paper_style, PaperStyle::DotGrid, "DotGrid");
                    });

                egui::ComboBox::from_id_salt("canvas_mode")
                    .selected_text(format!("{:?}", self.canvas_mode))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.canvas_mode, CanvasMode::Infinite, "Infinite");
                        ui.selectable_value(&mut self.canvas_mode, CanvasMode::A4, "A4");
                    });
                ui.separator();

                if ui.button("Undo").clicked() {
                    self.doc.undo();
                }
                if ui.button("Redo").clicked() {
                    self.doc.redo();
                }
                if ui.button("Send New").clicked() {
                    let delta = self.doc.strokes_since_last_send();
                    self.send_strokes(ctx, delta, true);
                }
                if ui.button("Send All").clicked() {
                    let all = self.doc.strokes().to_vec();
                    self.send_strokes(ctx, all, true);
                }
            });

            // Pairing & status strip
            ui.horizontal_wrapped(|ui| {
                if ui.button("Discover").clicked() {
                    self.trigger_discover(ctx);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.host_input)
                        .desired_width(145.0)
                        .hint_text("192.168.x.x:47821"),
                );
                if self.config.auth_token.is_none() {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pin_input)
                            .desired_width(70.0)
                            .hint_text("6-digit PIN"),
                    );
                    if ui.button("Pair").clicked() {
                        self.trigger_pair(ctx);
                    }
                }
                ui.separator();
                ui.label(&self.status_text);
            });
        });

        // Main infinite/paged canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(Color32::WHITE))
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                let resp = ui.allocate_rect(rect, Sense::click_and_drag());
                let painter = ui.painter_at(rect);

                self.draw_paper_background(&painter, rect);

                // Middle mouse or Pan tool pans the canvas
                if resp.dragged_by(egui::PointerButton::Middle)
                    || (self.tool == ActiveTool::Pan && resp.dragged_by(egui::PointerButton::Primary))
                {
                    self.pan += resp.drag_delta();
                }

                // Double-tap erase in Pen mode
                if self.tool == ActiveTool::Pen
                    && resp.clicked_by(egui::PointerButton::Primary)
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let w = self.screen_to_world(pos, rect.min);
                    let now_ms = self.epoch.elapsed().as_millis() as u64;
                    if let Some((tx, ty)) = self.double_tap.register_tap(w.x, w.y, now_ms) {
                        let removed = self.doc.erase_at(tx, ty, 12.0);
                        if removed > 0 {
                            self.status_text = format!("Double-tap erased {removed} stroke(s)");
                        }
                    }
                }

                // Primary pointer interactions
                match self.tool {
                    ActiveTool::Pen | ActiveTool::Highlighter => {
                        if resp.drag_started_by(egui::PointerButton::Primary)
                            && let Some(pos) = resp.interact_pointer_pos()
                        {
                            let w = self.screen_to_world(pos, rect.min);
                            self.active_filter = OneEuroFilter::default();
                            self.stroke_start = Instant::now();
                            let pt = self.active_filter.filter_point(StrokePoint {
                                x: w.x,
                                y: w.y,
                                pressure: 0.65,
                                dt_ms: 0,
                            });
                            let tool = if self.tool == ActiveTool::Highlighter {
                                ToolKind::Highlighter
                            } else {
                                ToolKind::Pen
                            };
                            let width = if tool == ToolKind::Highlighter {
                                self.pen_width * 4.5
                            } else {
                                self.pen_width
                            };
                            self.active_stroke = Some(Stroke {
                                id: self.doc.alloc_id(),
                                tool,
                                color: self.pen_color,
                                base_width: width,
                                points: vec![pt],
                            });
                        }

                        if resp.dragged_by(egui::PointerButton::Primary)
                            && self.active_stroke.is_some()
                            && let Some(pos) = resp.interact_pointer_pos()
                        {
                            let w = self.screen_to_world(pos, rect.min);
                            let dt_ms = self.stroke_start.elapsed().as_millis() as u32;
                            let pt = self.active_filter.filter_point(StrokePoint {
                                x: w.x,
                                y: w.y,
                                pressure: 0.65,
                                dt_ms,
                            });
                            if let Some(stroke) = self.active_stroke.as_mut() {
                                stroke.points.push(pt);
                            }
                        }

                        if resp.drag_stopped_by(egui::PointerButton::Primary)
                            && let Some(stroke) = self.active_stroke.take()
                        {
                            if self.tool == ActiveTool::Pen
                                && is_scratch_out_gesture(&stroke.points)
                                && let Some(b) = stroke_bounds(&stroke)
                            {
                                let n = self.doc.erase_in_rect(b);
                                self.status_text = format!("Scratch-out erased {n} stroke(s)");
                            } else {
                                self.doc.add_stroke(stroke);
                            }
                        }
                    }
                    ActiveTool::Eraser => {
                        if resp.dragged_by(egui::PointerButton::Primary)
                            && let Some(pos) = resp.interact_pointer_pos()
                        {
                            let w = self.screen_to_world(pos, rect.min);
                            self.doc.erase_at(w.x, w.y, 14.0);
                        }
                    }
                    ActiveTool::BoxSelect => {
                        if resp.drag_started_by(egui::PointerButton::Primary)
                            && let Some(pos) = resp.interact_pointer_pos()
                        {
                            let w = self.screen_to_world(pos, rect.min);
                            self.select_start = Some(w);
                            self.select_current = Some(w);
                        }
                        if resp.dragged_by(egui::PointerButton::Primary)
                            && let Some(pos) = resp.interact_pointer_pos()
                        {
                            self.select_current = Some(self.screen_to_world(pos, rect.min));
                        }
                        if resp.drag_stopped_by(egui::PointerButton::Primary)
                            && let (Some(a), Some(b)) =
                                (self.select_start.take(), self.select_current.take())
                        {
                            let sel = Rect {
                                x: a.x.min(b.x),
                                y: a.y.min(b.y),
                                width: (a.x - b.x).abs(),
                                height: (a.y - b.y).abs(),
                            };
                            let picked = self.doc.strokes_in_rect(sel);
                            self.send_strokes(ctx, picked, false);
                        }
                    }
                    ActiveTool::Pan => {}
                }

                // Render committed & active strokes
                for stroke in self.doc.strokes() {
                    self.draw_stroke(&painter, rect.min, stroke);
                }
                if let Some(active) = &self.active_stroke {
                    self.draw_stroke(&painter, rect.min, active);
                }

                // Render active selection box
                if let (Some(a), Some(b)) = (self.select_start, self.select_current) {
                    let sa = self.world_to_screen(a, rect.min);
                    let sb = self.world_to_screen(b, rect.min);
                    let sel_rect = EguiRect::from_two_pos(sa, sb);
                    painter.rect_filled(
                        sel_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(40, 120, 255, 30),
                    );
                    painter.rect_stroke(
                        sel_rect,
                        CornerRadius::ZERO,
                        EguiStroke::new(1.5_f32, Color32::from_rgb(40, 120, 255)),
                        StrokeKind::Inside,
                    );
                }

                // Green ACK confirmation border flash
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
    }
}
