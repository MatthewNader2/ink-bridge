use crate::gesture::{hit_test_stroke, rects_intersect, stroke_bounds, stroke_crosses_rect, stroke_fully_in_rect};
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
        const MAX_UNDO_STEPS: usize = 100;
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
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

    pub fn clear(&mut self) {
        if !self.strokes.is_empty() {
            self.snapshot_for_undo();
            self.strokes.clear();
        }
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

    pub fn snapshot_undo(&mut self) {
        self.snapshot_for_undo();
    }

    pub fn load_strokes(&mut self, strokes: Vec<Stroke>) {
        let max_id = strokes.iter().map(|s| s.id).max().unwrap_or(0);
        self.strokes = strokes;
        self.next_stroke_id = max_id + 1;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn strokes_by_ids(&self, ids: &[u64]) -> Vec<Stroke> {
        self.strokes
            .iter()
            .filter(|s| ids.contains(&s.id))
            .cloned()
            .collect()
    }

    pub fn translate_strokes_live(&mut self, ids: &[u64], dx: f32, dy: f32) {
        for s in &mut self.strokes {
            if ids.contains(&s.id) {
                for p in &mut s.points {
                    p.x += dx;
                    p.y += dy;
                }
            }
        }
    }

    pub fn scale_strokes_live(&mut self, ids: &[u64], anchor_x: f32, anchor_y: f32, sx: f32, sy: f32) {
        for s in &mut self.strokes {
            if ids.contains(&s.id) {
                for p in &mut s.points {
                    p.x = anchor_x + (p.x - anchor_x) * sx;
                    p.y = anchor_y + (p.y - anchor_y) * sy;
                }
            }
        }
    }

    pub fn delete_strokes(&mut self, ids: &[u64]) -> usize {
        let before = self.strokes.len();
        if !self.strokes.iter().any(|s| ids.contains(&s.id)) {
            return 0;
        }
        self.snapshot_for_undo();
        self.strokes.retain(|s| !ids.contains(&s.id));
        before - self.strokes.len()
    }

    pub fn recolor_strokes(&mut self, ids: &[u64], color: [u8; 4]) {
        if !self.strokes.iter().any(|s| ids.contains(&s.id)) {
            return;
        }
        self.snapshot_for_undo();
        for s in &mut self.strokes {
            if ids.contains(&s.id) {
                s.color = color;
            }
        }
    }

    pub fn duplicate_strokes(&mut self, ids: &[u64], dx: f32, dy: f32) -> Vec<u64> {
        let originals = self.strokes_by_ids(ids);
        if originals.is_empty() {
            return Vec::new();
        }
        self.snapshot_for_undo();
        let mut new_ids = Vec::with_capacity(originals.len());
        for mut s in originals {
            let id = self.alloc_id();
            s.id = id;
            for p in &mut s.points {
                p.x += dx;
                p.y += dy;
            }
            self.strokes.push(s);
            new_ids.push(id);
        }
        new_ids
    }

    /// SolidWorks Left->Right (Blue): selects strokes completely enclosed by `selection`.
    pub fn strokes_window_select(&self, selection: Rect) -> Vec<Stroke> {
        self.strokes
            .iter()
            .filter(|s| stroke_fully_in_rect(s, selection))
            .cloned()
            .collect()
    }

    /// SolidWorks Right->Left (Green): selects strokes whose ink touches or crosses `selection`.
    pub fn strokes_crossing_select(&self, selection: Rect) -> Vec<Stroke> {
        self.strokes
            .iter()
            .filter(|s| stroke_crosses_rect(s, selection))
            .cloned()
            .collect()
    }

    pub fn rotate_strokes_live(&mut self, ids: &[u64], cx: f32, cy: f32, angle_rad: f32) {
        let (sin_a, cos_a) = angle_rad.sin_cos();
        for s in &mut self.strokes {
            if ids.contains(&s.id) {
                for p in &mut s.points {
                    let dx = p.x - cx;
                    let dy = p.y - cy;
                    p.x = cx + dx * cos_a - dy * sin_a;
                    p.y = cy + dx * sin_a + dy * cos_a;
                }
            }
        }
    }

    pub fn flip_strokes_horizontal(&mut self, ids: &[u64], cx: f32) {
        if !self.strokes.iter().any(|s| ids.contains(&s.id)) {
            return;
        }
        self.snapshot_for_undo();
        for s in &mut self.strokes {
            if ids.contains(&s.id) {
                for p in &mut s.points {
                    p.x = 2.0 * cx - p.x;
                }
            }
        }
    }
}
