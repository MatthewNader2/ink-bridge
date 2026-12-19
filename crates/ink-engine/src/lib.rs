pub mod canvas;
pub mod filter;
pub mod gesture;
pub mod spline;

#[cfg(test)]
mod tests {
    use super::*;
    use ink_protocol::{Stroke, StrokePoint, ToolKind};

    fn pt(x: f32, y: f32, pressure: f32, dt_ms: u32) -> StrokePoint {
        StrokePoint { x, y, pressure, dt_ms }
    }

    #[test]
    fn one_euro_reduces_jitter() {
        let noisy = vec![
            pt(10.0, 10.0, 0.5, 0),
            pt(10.8, 9.2, 0.5, 16),
            pt(9.3, 10.7, 0.5, 32),
            pt(10.6, 9.4, 0.5, 48),
        ];
        let smooth = filter::smooth_stroke_points(&noisy);
        let raw_span = 10.8 - 9.3;
        let smooth_min = smooth.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let smooth_max = smooth.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        assert!(smooth_max - smooth_min < raw_span);
    }

    #[test]
    fn double_tap_and_scratch_out_gestures() {
        let mut det = gesture::DoubleTapDetector::default();
        assert!(det.register_tap(100.0, 100.0, 1000).is_none());
        assert!(det.register_tap(103.0, 102.0, 1180).is_some());
        // Too slow should not trigger
        assert!(det.register_tap(50.0, 50.0, 2000).is_none());
        assert!(det.register_tap(51.0, 51.0, 2600).is_none());

        let scribble = vec![
            pt(0.0, 0.0, 0.6, 0),
            pt(40.0, 2.0, 0.6, 20),
            pt(5.0, 6.0, 0.6, 40),
            pt(45.0, 9.0, 0.6, 60),
            pt(8.0, 12.0, 0.6, 80),
            pt(42.0, 15.0, 0.6, 100),
        ];
        assert!(gesture::is_scratch_out_gesture(&scribble));
    }

    #[test]
    fn delta_send_and_double_tap_erase() {
        let mut doc = canvas::InkDocument::new();
        let id1 = doc.alloc_id();
        doc.add_stroke(Stroke {
            id: id1,
            tool: ToolKind::Pen,
            color: [0, 0, 0, 255],
            base_width: 3.0,
            points: vec![pt(0.0, 0.0, 0.7, 0), pt(50.0, 0.0, 0.7, 16)],
        });
        doc.mark_sent();

        let id2 = doc.alloc_id();
        doc.add_stroke(Stroke {
            id: id2,
            tool: ToolKind::Pen,
            color: [0, 0, 0, 255],
            base_width: 3.0,
            points: vec![pt(0.0, 40.0, 0.7, 0), pt(50.0, 40.0, 0.7, 16)],
        });

        let delta = doc.strokes_since_last_send();
        assert_eq!(delta.len(), 1);
        assert_eq!(delta[0].id, id2);

        assert_eq!(doc.erase_at(25.0, 40.0, 6.0), 1);
        assert_eq!(doc.strokes().len(), 1);
        assert!(doc.undo());
        assert_eq!(doc.strokes().len(), 2);
    }

    #[test]
    fn inner_shape_selected_without_outer_ring() {
        let mut doc = canvas::InkDocument::new();
        // Hollow outer square: (0,0) -> (200,0) -> (200,200) -> (0,200) -> (0,0)
        let outer = doc.alloc_id();
        doc.add_stroke(Stroke {
            id: outer,
            tool: ToolKind::Pen,
            color: [0, 0, 0, 255],
            base_width: 2.0,
            points: vec![
                pt(0.0, 0.0, 0.7, 0),
                pt(200.0, 0.0, 0.7, 10),
                pt(200.0, 200.0, 0.7, 20),
                pt(0.0, 200.0, 0.7, 30),
                pt(0.0, 0.0, 0.7, 40),
            ],
        });
        // Small inner line inside (80,80)..(120,120)
        let inner = doc.alloc_id();
        doc.add_stroke(Stroke {
            id: inner,
            tool: ToolKind::Pen,
            color: [0, 0, 0, 255],
            base_width: 2.0,
            points: vec![pt(80.0, 80.0, 0.7, 0), pt(120.0, 120.0, 0.7, 10)],
        });

        let sel = ink_protocol::Rect { x: 60.0, y: 60.0, width: 80.0, height: 80.0 };
        let win = doc.strokes_window_select(sel);
        let cross = doc.strokes_crossing_select(sel);
        assert_eq!(win.len(), 1);
        assert_eq!(win[0].id, inner);
        assert_eq!(cross.len(), 1);
        assert_eq!(cross[0].id, inner);
    }
}
