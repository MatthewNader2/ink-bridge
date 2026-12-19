use ink_protocol::{Rect, Stroke, StrokePoint};

pub fn stroke_bounds(stroke: &Stroke) -> Option<Rect> {
    let first = stroke.points.first()?;
    let (mut min_x, mut max_x) = (first.x, first.x);
    let (mut min_y, mut max_y) = (first.y, first.y);
    for p in &stroke.points[1..] {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    Some(Rect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    })
}

pub fn rects_intersect(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.width
        && a.x + a.width >= b.x
        && a.y <= b.y + b.height
        && a.y + a.height >= b.y
}

fn dist_sq_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= f32::EPSILON {
        let dx = px - ax;
        let dy = py - ay;
        return dx * dx + dy * dy;
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let cx = ax + t * abx;
    let cy = ay + t * aby;
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy
}

/// Fast AABB-rejected hit test against a stroke polyline.
pub fn hit_test_stroke(stroke: &Stroke, x: f32, y: f32, radius: f32) -> bool {
    let Some(b) = stroke_bounds(stroke) else {
        return false;
    };
    let pad = radius + stroke.base_width * 0.5;
    if x < b.x - pad || x > b.x + b.width + pad || y < b.y - pad || y > b.y + b.height + pad {
        return false;
    }

    let r_sq = pad * pad;
    if stroke.points.len() == 1 {
        let p = stroke.points[0];
        let dx = x - p.x;
        let dy = y - p.y;
        return dx * dx + dy * dy <= r_sq;
    }

    stroke
        .points
        .windows(2)
        .any(|w| dist_sq_to_segment(x, y, w[0].x, w[0].y, w[1].x, w[1].y) <= r_sq)
}

/// Detects MS Journal-style double-tap with stylus to erase targeted stroke.
#[derive(Debug, Default)]
pub struct DoubleTapDetector {
    last_tap: Option<(f32, f32, u64)>,
}

impl DoubleTapDetector {
    pub const MAX_INTERVAL_MS: u64 = 320;
    pub const MAX_DISTANCE_PX: f32 = 14.0;

    /// Returns `Some((x, y))` when a double-tap is confirmed.
    pub fn register_tap(&mut self, x: f32, y: f32, now_ms: u64) -> Option<(f32, f32)> {
        if let Some((lx, ly, lt)) = self.last_tap {
            let dt = now_ms.saturating_sub(lt);
            let dist = ((x - lx).powi(2) + (y - ly).powi(2)).sqrt();
            if dt <= Self::MAX_INTERVAL_MS && dist <= Self::MAX_DISTANCE_PX {
                self.last_tap = None;
                return Some((x, y));
            }
        }
        self.last_tap = Some((x, y, now_ms));
        None
    }
}

/// Detects an MS Journal-style horizontal scratch-out (zig-zag) erase gesture.
pub fn is_scratch_out_gesture(points: &[StrokePoint]) -> bool {
    if points.len() < 6 {
        return false;
    }

    let mut reversals = 0u32;
    let mut last_dir: i8 = 0;
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;

    for w in points.windows(2) {
        let dx = w[1].x - w[0].x;
        min_x = min_x.min(w[0].x).min(w[1].x);
        max_x = max_x.max(w[0].x).max(w[1].x);
        min_y = min_y.min(w[0].y).min(w[1].y);
        max_y = max_y.max(w[0].y).max(w[1].y);

        if dx.abs() < 4.0 {
            continue;
        }
        let dir = if dx > 0.0 { 1 } else { -1 };
        if last_dir != 0 && dir != last_dir {
            reversals += 1;
        }
        last_dir = dir;
    }

    let width = max_x - min_x;
    let height = (max_y - min_y).max(1.0);
    reversals >= 3 && width >= 25.0 && (width / height) >= 0.8
}
