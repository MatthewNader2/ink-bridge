use anyhow::{Result, bail};
use ink_engine::{canvas::InkDocument, filter, spline};
use ink_protocol::{Rect, Stroke, ToolKind};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke as SkiaStroke, Transform,
};

const MAX_EXPORT_DIM: u32 = 2048;
const DEFAULT_PADDING: f32 = 24.0;

/// Renders vector strokes onto a clean white, grid-stripped PNG optimized for vision LLMs.
pub fn render_strokes_to_png(
    strokes: &[Stroke],
    bounds: Option<Rect>,
    target_scale: f32,
) -> Result<(u32, u32, Vec<u8>)> {
    if strokes.is_empty() {
        bail!("cannot render empty stroke list");
    }

    let rect = bounds
        .filter(|r| r.width > 1.0 && r.height > 1.0)
        .or_else(|| InkDocument::compute_bounds(strokes, DEFAULT_PADDING))
        .ok_or_else(|| anyhow::anyhow!("strokes have no points"))?;

    let mut scale = target_scale.clamp(1.0, 4.0);
    let max_side = rect.width.max(rect.height);
    if max_side * scale > MAX_EXPORT_DIM as f32 {
        scale = (MAX_EXPORT_DIM as f32) / max_side;
    }

    let px_w = ((rect.width * scale).ceil() as u32).clamp(1, MAX_EXPORT_DIM);
    let px_h = ((rect.height * scale).ceil() as u32).clamp(1, MAX_EXPORT_DIM);

    let mut pixmap =
        Pixmap::new(px_w, px_h).ok_or_else(|| anyhow::anyhow!("invalid pixmap {px_w}x{px_h}"))?;
    pixmap.fill(Color::WHITE);

    for stroke in strokes {
        let smoothed = filter::smooth_stroke_points(&stroke.points);
        let samples = spline::interpolate_stroke(&smoothed, stroke.base_width, 4);
        if samples.is_empty() {
            continue;
        }

        let mut paint = Paint::default();
        let [r, g, b, a] = stroke.color;
        let alpha = match stroke.tool {
            ToolKind::Pen => a,
            ToolKind::Highlighter => a.min(96),
        };
        paint.set_color_rgba8(r, g, b, alpha);
        paint.anti_alias = true;

        if samples.len() == 1 {
            let s = samples[0];
            let cx = (s.x - rect.x) * scale;
            let cy = (s.y - rect.y) * scale;
            if let Some(circle) = PathBuilder::from_circle(cx, cy, s.radius * scale) {
                pixmap.fill_path(
                    &circle,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            continue;
        }

        for w in samples.windows(2) {
            let mut pb = PathBuilder::new();
            pb.move_to((w[0].x - rect.x) * scale, (w[0].y - rect.y) * scale);
            pb.line_to((w[1].x - rect.x) * scale, (w[1].y - rect.y) * scale);
            if let Some(path) = pb.finish() {
                let style = SkiaStroke {
                    width: (w[0].radius + w[1].radius) * scale,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..SkiaStroke::default()
                };
                pixmap.stroke_path(&path, &paint, &style, Transform::identity(), None);
            }
        }
    }

    let png_bytes = pixmap.encode_png()?;
    Ok((px_w, px_h, png_bytes))
}
