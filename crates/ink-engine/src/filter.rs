use ink_protocol::StrokePoint;
use std::f32::consts::PI;

#[derive(Debug, Clone)]
struct LowPass {
    prev: Option<f32>,
}

impl LowPass {
    fn new() -> Self {
        Self { prev: None }
    }

    fn filter(&mut self, value: f32, alpha: f32) -> f32 {
        let out = match self.prev {
            Some(p) => alpha * value + (1.0 - alpha) * p,
            None => value,
        };
        self.prev = Some(out);
        out
    }
}

/// 1-Euro adaptive filter (Casiez et al.) for low-latency stylus smoothing.
#[derive(Debug, Clone)]
pub struct OneEuroFilter {
    min_cutoff: f32,
    beta: f32,
    d_cutoff: f32,
    x_filt: LowPass,
    dx_filt: LowPass,
    y_filt: LowPass,
    dy_filt: LowPass,
    p_filt: LowPass,
    last_x: Option<f32>,
    last_y: Option<f32>,
    last_dt_ms: u32,
}

impl Default for OneEuroFilter {
    fn default() -> Self {
        Self::new(1.2, 0.007, 1.0)
    }
}

impl OneEuroFilter {
    pub fn new(min_cutoff: f32, beta: f32, d_cutoff: f32) -> Self {
        Self {
            min_cutoff,
            beta,
            d_cutoff,
            x_filt: LowPass::new(),
            dx_filt: LowPass::new(),
            y_filt: LowPass::new(),
            dy_filt: LowPass::new(),
            p_filt: LowPass::new(),
            last_x: None,
            last_y: None,
            last_dt_ms: 0,
        }
    }

    fn alpha(cutoff: f32, dt_sec: f32) -> f32 {
        let tau = 1.0 / (2.0 * PI * cutoff);
        1.0 / (1.0 + tau / dt_sec)
    }

    pub fn filter_point(&mut self, pt: StrokePoint) -> StrokePoint {
        let delta_ms = pt.dt_ms.saturating_sub(self.last_dt_ms).max(1);
        let dt_sec = delta_ms as f32 / 1000.0;
        self.last_dt_ms = pt.dt_ms;

        let dx = self.last_x.map_or(0.0, |lx| (pt.x - lx) / dt_sec);
        let dy = self.last_y.map_or(0.0, |ly| (pt.y - ly) / dt_sec);

        let a_d = Self::alpha(self.d_cutoff, dt_sec);
        let edx = self.dx_filt.filter(dx, a_d);
        let edy = self.dy_filt.filter(dy, a_d);

        let speed = (edx * edx + edy * edy).sqrt();
        let cutoff = self.min_cutoff + self.beta * speed;
        let a = Self::alpha(cutoff, dt_sec);

        let fx = self.x_filt.filter(pt.x, a);
        let fy = self.y_filt.filter(pt.y, a);
        let fp = self.p_filt.filter(pt.pressure.clamp(0.0, 1.0), 0.35);

        self.last_x = Some(fx);
        self.last_y = Some(fy);

        StrokePoint {
            x: fx,
            y: fy,
            pressure: fp,
            dt_ms: pt.dt_ms,
        }
    }
}

pub fn smooth_stroke_points(points: &[StrokePoint]) -> Vec<StrokePoint> {
    let mut filter = OneEuroFilter::default();
    points.iter().map(|&p| filter.filter_point(p)).collect()
}
