use crate::win_stylus;
use eframe::egui::{self, Pos2, TouchId, TouchPhase, Vec2};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
struct TouchTrack {
    start_pos: Pos2,
    last_pos: Pos2,
    max_travel: f32,
}

#[derive(Debug, Default)]
pub struct GestureAction {
    pub pan_delta: Vec2,
    pub zoom_factor: f32,
    pub zoom_center: Option<Pos2>,
    pub undo: bool,
    pub redo: bool,
}

pub struct TouchGestureState {
    active: HashMap<u64, TouchTrack>,
    peak_fingers: usize,
    gesture_start: Option<Instant>,
    gesture_max_travel: f32,
}

impl Default for TouchGestureState {
    fn default() -> Self {
        Self {
            active: HashMap::new(),
            peak_fingers: 0,
            gesture_start: None,
            gesture_max_travel: 0.0,
        }
    }
}

impl TouchGestureState {
    pub fn is_touch_active(&self) -> bool {
        !self.active.is_empty()
    }

    /// Processes touch + pinch-zoom + Ctrl-scroll events for the canvas.
    pub fn process(
        &mut self,
        ctx: &egui::Context,
        canvas_rect: egui::Rect,
        pen_only_draw: bool,
    ) -> GestureAction {
        let mut action = GestureAction {
            zoom_factor: 1.0,
            ..Default::default()
        };

        let pen_active = win_stylus::is_pen_recent();
        if pen_active {
            // Hardware palm & pen rejection: never treat pen or resting palm as finger pan/pinch
            self.active.clear();
            self.peak_fingers = 0;
            self.gesture_start = None;
            self.gesture_max_travel = 0.0;
        }

        // 1. Multi-touch pinch-to-zoom & two-finger pan (disabled while pen is active)
        if !pen_active && let Some(mt) = ctx.input(|i| i.multi_touch()) {
            if (mt.zoom_delta - 1.0).abs() > 0.0005 {
                action.zoom_factor = mt.zoom_delta;
                action.zoom_center = Some(mt.center_pos);
            }
            if mt.translation_delta.length_sq() > 0.0 {
                action.pan_delta += mt.translation_delta;
            }
        } else {
            // Desktop fallback: Ctrl + scroll wheel or trackpad pinch
            let z = ctx.input(|i| i.zoom_delta());
            if (z - 1.0).abs() > 0.0005 {
                action.zoom_factor = z;
                action.zoom_center = ctx
                    .input(|i| i.pointer.hover_pos())
                    .or(Some(canvas_rect.center()));
            }
        }

        // 2. Track individual fingers for 1-finger pan + 2/3-finger tap Undo/Redo
        let touch_events: Vec<(TouchId, TouchPhase, Pos2)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|ev| match ev {
                    egui::Event::Touch { id, phase, pos, .. } => Some((*id, *phase, *pos)),
                    _ => None,
                })
                .collect()
        });

        for (id, phase, pos) in touch_events {
            if pen_active || win_stylus::is_pen_pointer(id.0) {
                self.active.remove(&id.0);
                continue;
            }
            match phase {
                TouchPhase::Start => {
                    if !canvas_rect.contains(pos) {
                        continue;
                    }
                    if self.active.is_empty() {
                        self.gesture_start = Some(Instant::now());
                        self.peak_fingers = 0;
                        self.gesture_max_travel = 0.0;
                    }
                    self.active.insert(
                        id.0,
                        TouchTrack {
                            start_pos: pos,
                            last_pos: pos,
                            max_travel: 0.0,
                        },
                    );
                    self.peak_fingers = self.peak_fingers.max(self.active.len());
                }
                TouchPhase::Move => {
                    if let Some(t) = self.active.get_mut(&id.0) {
                        let delta = pos - t.last_pos;
                        t.last_pos = pos;
                        t.max_travel = t.max_travel.max(pos.distance(t.start_pos));
                        self.gesture_max_travel = self.gesture_max_travel.max(t.max_travel);

                        // 1-finger swipe navigates the canvas in Pen-Only mode
                        if pen_only_draw && self.active.len() == 1 {
                            action.pan_delta += delta;
                        }
                    }
                }
                TouchPhase::End | TouchPhase::Cancel => {
                    self.active.remove(&id.0);
                    if self.active.is_empty() {
                        if let Some(started) = self.gesture_start.take() {
                            let elapsed_ms = started.elapsed().as_millis();
                            if elapsed_ms <= 280 && self.gesture_max_travel <= 16.0 {
                                if self.peak_fingers == 2 {
                                    action.undo = true;
                                } else if self.peak_fingers == 3 {
                                    action.redo = true;
                                }
                            }
                        }
                        self.peak_fingers = 0;
                        self.gesture_max_travel = 0.0;
                    }
                }
            }
        }

        action
    }
}
