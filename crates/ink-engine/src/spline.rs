use ink_protocol::StrokePoint;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderedSample {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// Maps normalized stylus pressure [0.0, 1.0] to stroke radius with a soft gamma curve.
pub fn pressure_to_radius(pressure: f32, base_width: f32) -> f32 {
    let p = pressure.clamp(0.0, 1.0);
    let factor = 0.25 + 0.75 * p.powf(0.7);
    (base_width * factor * 0.5).max(0.4)
}

fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Evaluates a smooth Catmull-Rom polyline with pressure-derived radii.
pub fn interpolate_stroke(
    points: &[StrokePoint],
    base_width: f32,
    subdivisions: usize,
) -> Vec<RenderedSample> {
    if points.is_empty() {
        return Vec::new();
    }
    if points.len() == 1 {
        let p = points[0];
        return vec![RenderedSample {
            x: p.x,
            y: p.y,
            radius: pressure_to_radius(p.pressure, base_width),
        }];
    }

    let steps = subdivisions.max(1);
    let mut out = Vec::with_capacity((points.len() - 1) * steps + 1);

    for i in 0..(points.len() - 1) {
        let p0 = points[i.saturating_sub(1)];
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = points[(i + 2).min(points.len() - 1)];

        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let x = catmull_rom(p0.x, p1.x, p2.x, p3.x, t);
            let y = catmull_rom(p0.y, p1.y, p2.y, p3.y, t);
            let pressure = p1.pressure + (p2.pressure - p1.pressure) * t;
            out.push(RenderedSample {
                x,
                y,
                radius: pressure_to_radius(pressure, base_width),
            });
        }
    }

    let last = *points.last().unwrap();
    out.push(RenderedSample {
        x: last.x,
        y: last.y,
        radius: pressure_to_radius(last.pressure, base_width),
    });
    out
}
