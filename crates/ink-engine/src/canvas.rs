use crate::gesture::{hit_test_stroke, rects_intersect, stroke_bounds};
use ink_protocol::{Rect, Stroke};

#[derive(Debug, Default)]
pub struct InkDocument {
    strokes: Vec<Stroke>,
    undo_stack: Vec<Vec<Stroke>>,
    redo_stack: Vec<Vec<Stroke>>,
    last_sent_stroke_id: u64,
    next_stroke_id: u64,
}

impl InkDocument {
    pub fn new() -> Self {
        Self {
            next_stroke_id: 1,
            ..Self::default()
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_stroke_id;
        self.next_stroke_id += 1;
        id
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    fn snapshot_for_undo(&mut self) {
        self.undo_stack.push(self.strokes.clone());
        self.redo_stack.clear();
    }

    pub fn add_stroke(&mut self, stroke: Stroke) {
        self.snapshot_for_undo();
        self.strokes.push(stroke);
    }

    /// Erases all strokes hit at (x, y); returns how many were removed.
    pub fn erase_at(&mut self, x: f32, y: f32, radius: f32) -> usize {
        let before = self.strokes.len();
        if !self.strokes.iter().any(|s| hit_test_stroke(s, x, y, radius)) {
            return 0;
        }
        self.snapshot_for_undo();
        self.strokes.retain(|s| !hit_test_stroke(s, x, y, radius));
        before - self.strokes.len()
    }

    /// Erases all strokes whose bounding box intersects `region` (used by scratch-out).
    pub fn erase_in_rect(&mut self, region: Rect) -> usize {
        let before = self.strokes.len();
        let any_hit = self
            .strokes
            .iter()
            .filter_map(stroke_bounds)
            .any(|b| rects_intersect(b, region));
        if !any_hit {
            return 0;
        }
        self.snapshot_for_undo();
        self.strokes
            .retain(|s| stroke_bounds(s).is_none_or(|b| !rects_intersect(b, region)));
        before - self.strokes.len()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(std::mem::replace(&mut self.strokes, prev));
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(std::mem::replace(&mut self.strokes, next));
            true
        } else {
            false
        }
    }

    /// Returns strokes overlapping a manual box selection.
    pub fn strokes_in_rect(&self, selection: Rect) -> Vec<Stroke> {
        self.strokes
            .iter()
            .filter(|s| stroke_bounds(s).is_some_and(|b| rects_intersect(b, selection)))
            .cloned()
            .collect()
    }

    /// Returns all strokes written since the last `mark_sent()` call ("Send Delta").
    pub fn strokes_since_last_send(&self) -> Vec<Stroke> {
        self.strokes
            .iter()
            .filter(|s| s.id > self.last_sent_stroke_id)
            .cloned()
            .collect()
    }

    pub fn mark_sent(&mut self) {
        if let Some(max_id) = self.strokes.iter().map(|s| s.id).max() {
            self.last_sent_stroke_id = max_id;
        }
    }

    /// Tight bounding box around a slice of strokes with uniform padding.
    pub fn compute_bounds(strokes: &[Stroke], padding: f32) -> Option<Rect> {
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut found = false;

        for s in strokes {
            if let Some(b) = stroke_bounds(s) {
                found = true;
                min_x = min_x.min(b.x);
                min_y = min_y.min(b.y);
                max_x = max_x.max(b.x + b.width);
                max_y = max_y.max(b.y + b.height);
            }
        }
        if !found {
            return None;
        }
        Some(Rect {
            x: min_x - padding,
            y: min_y - padding,
            width: (max_x - min_x) + padding * 2.0,
            height: (max_y - min_y) + padding * 2.0,
        })
    }
}
