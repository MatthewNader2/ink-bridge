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

/// Snaps a rough freehand stroke into a crisp straight line or circle when held still.
pub fn try_snap_shape(points: &[StrokePoint]) -> Option<(&'static str, Vec<StrokePoint>)> {
    if points.len() < 6 {
        return None;
    }
    let first = points[0];
    let last = *points.last()?;
    let chord = ((last.x - first.x).powi(2) + (last.y - first.y).powi(2)).sqrt();

    // 1. Straight line check
    if chord >= 45.0 {
        let max_dev = points
            .iter()
            .map(|p| dist_sq_to_segment(p.x, p.y, first.x, first.y, last.x, last.y).sqrt())
            .fold(0.0_f32, f32::max);
        if max_dev <= chord * 0.08 {
            return Some((
                "Snapped to line",
                vec![
                    StrokePoint { pressure: 0.7, ..first },
                    StrokePoint { pressure: 0.7, ..last },
                ],
            ));
        }
    }

    // 2. Circle check
    let n = points.len() as f32;
    let cx = points.iter().map(|p| p.x).sum::<f32>() / n;
    let cy = points.iter().map(|p| p.y).sum::<f32>() / n;
    let radii: Vec<f32> = points
        .iter()
        .map(|p| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt())
        .collect();
    let mean_r = radii.iter().sum::<f32>() / n;
    if mean_r >= 20.0 && chord <= mean_r * 0.85 {
        let var = radii.iter().map(|r| (r - mean_r).powi(2)).sum::<f32>() / n;
        if var.sqrt() <= mean_r * 0.20 {
            let steps = 48usize;
            let mut circle = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                circle.push(StrokePoint {
                    x: cx + mean_r * a.cos(),
                    y: cy + mean_r * a.sin(),
                    pressure: 0.7,
                    dt_ms: (i as u32) * 4,
                });
            }
            return Some(("Snapped to circle", circle));
        }
    }

    None
}

pub fn point_in_rect(x: f32, y: f32, r: Rect) -> bool {
    x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height
}

fn ccw(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

fn segments_intersect(
    ax: f32, ay: f32, bx: f32, by: f32,
    cx: f32, cy: f32, dx: f32, dy: f32,
) -> bool {
    let d1 = ccw(cx, cy, dx, dy, ax, ay);
    let d2 = ccw(cx, cy, dx, dy, bx, by);
    let d3 = ccw(ax, ay, bx, by, cx, cy);
    let d4 = ccw(ax, ay, bx, by, dx, dy);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

fn segment_intersects_rect(ax: f32, ay: f32, bx: f32, by: f32, r: Rect) -> bool {
    if point_in_rect(ax, ay, r) || point_in_rect(bx, by, r) {
        return true;
    }
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
    segments_intersect(ax, ay, bx, by, x0, y0, x1, y0)
        || segments_intersect(ax, ay, bx, by, x1, y0, x1, y1)
        || segments_intersect(ax, ay, bx, by, x1, y1, x0, y1)
        || segments_intersect(ax, ay, bx, by, x0, y1, x0, y0)
}

/// SolidWorks Left->Right (Window): every point of the stroke must lie inside `r`.
pub fn stroke_fully_in_rect(stroke: &Stroke, r: Rect) -> bool {
    let Some(b) = stroke_bounds(stroke) else {
        return false;
    };
    b.x >= r.x
        && b.y >= r.y
        && (b.x + b.width) <= (r.x + r.width)
        && (b.y + b.height) <= (r.y + r.height)
}

/// SolidWorks Right->Left (Crossing): true iff actual ink segments touch or enter `r`.
pub fn stroke_crosses_rect(stroke: &Stroke, r: Rect) -> bool {
    let Some(b) = stroke_bounds(stroke) else {
        return false;
    };
    if !rects_intersect(b, r) {
        return false;
    }
    if stroke.points.len() == 1 {
        let p = stroke.points[0];
        return point_in_rect(p.x, p.y, r);
    }
    stroke
        .points
        .windows(2)
        .any(|w| segment_intersects_rect(w[0].x, w[0].y, w[1].x, w[1].y, r))
}
