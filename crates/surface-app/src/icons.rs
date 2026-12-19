use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Pen,
    Highlighter,
    Line,
    Rect,
    Eraser,
    BoxSend,
    Pan,
    Undo,
    Redo,
    Trash,
    Paper,
    Send,
    Duplicate,
    Lock,
    Unlock,
    FlipH,
}

pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    selected: bool,
    dark: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let painter = ui.painter();

    let bg = if selected {
        if dark {
            Color32::from_rgb(37, 65, 115)
        } else {
            Color32::from_rgb(219, 234, 254)
        }
    } else if resp.hovered() {
        if dark {
            Color32::from_rgb(52, 60, 76)
        } else {
            Color32::from_rgb(241, 245, 249)
        }
    } else {
        Color32::TRANSPARENT
    };

    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(8), bg);
    }

    let fg = if selected {
        if dark {
            Color32::from_rgb(147, 197, 253)
        } else {
            Color32::from_rgb(29, 78, 216)
        }
    } else if dark {
        Color32::from_rgb(215, 222, 235)
    } else {
        Color32::from_rgb(45, 55, 72)
    };

    paint_icon(painter, rect.shrink(6.0), icon, fg);
    resp.on_hover_text(tooltip)
}

pub fn paint_icon(painter: &egui::Painter, r: Rect, icon: Icon, col: Color32) {
    let s = Stroke::new(1.6_f32, col);
    let c = r.center();
    let w = r.width();
    let h = r.height();
    let pt = |nx: f32, ny: f32| Pos2::new(r.left() + nx * w, r.top() + ny * h);

    match icon {
        Icon::Pen => {
            // Angled stylus body + tip
            painter.line_segment([pt(0.18, 0.82), pt(0.76, 0.24)], Stroke::new(2.0_f32, col));
            painter.line_segment([pt(0.66, 0.14), pt(0.86, 0.34)], s);
            painter.line_segment([pt(0.14, 0.86), pt(0.28, 0.82)], s);
            painter.line_segment([pt(0.14, 0.86), pt(0.18, 0.72)], s);
        }
        Icon::Highlighter => {
            // Chiseled marker + highlight underline
            painter.line_segment([pt(0.26, 0.66), pt(0.74, 0.18)], Stroke::new(3.2_f32, col));
            painter.line_segment([pt(0.16, 0.76), pt(0.32, 0.72)], s);
            painter.line_segment(
                [pt(0.14, 0.88), pt(0.86, 0.88)],
                Stroke::new(2.2_f32, Color32::from_rgb(234, 179, 8)),
            );
        }
        Icon::Line => {
            painter.line_segment([pt(0.16, 0.84), pt(0.84, 0.16)], s);
            painter.circle_filled(pt(0.16, 0.84), 2.1, col);
            painter.circle_filled(pt(0.84, 0.16), 2.1, col);
        }
        Icon::Rect => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.14, 0.2), pt(0.86, 0.8)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
        }
        Icon::Eraser => {
            // Tilted block eraser + base line
            let pts = [pt(0.2, 0.68), pt(0.6, 0.22), pt(0.86, 0.44), pt(0.46, 0.84)];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], s);
            }
            painter.line_segment([pts[3], pts[0]], s);
            painter.line_segment([pt(0.15, 0.86), pt(0.85, 0.86)], s);
        }
        Icon::BoxSend => {
            // Corner brackets (selection box) + small arrow
            let b = [
                (pt(0.14, 0.34), pt(0.14, 0.14), pt(0.34, 0.14)),
                (pt(0.66, 0.14), pt(0.86, 0.14), pt(0.86, 0.34)),
                (pt(0.14, 0.66), pt(0.14, 0.86), pt(0.34, 0.86)),
            ];
            for (p0, p1, p2) in b {
                painter.line_segment([p0, p1], s);
                painter.line_segment([p1, p2], s);
            }
            // Mini send arrow in bottom-right
            painter.line_segment([pt(0.48, 0.52), pt(0.86, 0.86)], s);
            painter.line_segment([pt(0.86, 0.86), pt(0.62, 0.86)], s);
            painter.line_segment([pt(0.86, 0.86), pt(0.86, 0.62)], s);
        }
        Icon::Pan => {
            // 4-way navigation arrows
            painter.line_segment([pt(0.5, 0.14), pt(0.5, 0.86)], s);
            painter.line_segment([pt(0.14, 0.5), pt(0.86, 0.5)], s);
            for (tip, a, b) in [
                (pt(0.5, 0.14), pt(0.38, 0.26), pt(0.62, 0.26)),
                (pt(0.5, 0.86), pt(0.38, 0.74), pt(0.62, 0.74)),
                (pt(0.14, 0.5), pt(0.26, 0.38), pt(0.26, 0.62)),
                (pt(0.86, 0.5), pt(0.74, 0.38), pt(0.74, 0.62)),
            ] {
                painter.line_segment([tip, a], s);
                painter.line_segment([tip, b], s);
            }
        }
        Icon::Undo => {
            painter.line_segment([pt(0.22, 0.42), pt(0.68, 0.42)], s);
            painter.line_segment([pt(0.68, 0.42), pt(0.82, 0.56)], s);
            painter.line_segment([pt(0.82, 0.56), pt(0.68, 0.74)], s);
            painter.line_segment([pt(0.68, 0.74), pt(0.36, 0.74)], s);
            painter.line_segment([pt(0.22, 0.42), pt(0.38, 0.26)], s);
            painter.line_segment([pt(0.22, 0.42), pt(0.38, 0.58)], s);
        }
        Icon::Redo => {
            painter.line_segment([pt(0.78, 0.42), pt(0.32, 0.42)], s);
            painter.line_segment([pt(0.32, 0.42), pt(0.18, 0.56)], s);
            painter.line_segment([pt(0.18, 0.56), pt(0.32, 0.74)], s);
            painter.line_segment([pt(0.32, 0.74), pt(0.64, 0.74)], s);
            painter.line_segment([pt(0.78, 0.42), pt(0.62, 0.26)], s);
            painter.line_segment([pt(0.78, 0.42), pt(0.62, 0.58)], s);
        }
        Icon::Trash => {
            painter.line_segment([pt(0.18, 0.26), pt(0.82, 0.26)], s);
            painter.line_segment([pt(0.38, 0.14), pt(0.62, 0.14)], s);
            painter.rect_stroke(
                Rect::from_min_max(pt(0.26, 0.26), pt(0.74, 0.86)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([pt(0.42, 0.42), pt(0.42, 0.72)], s);
            painter.line_segment([pt(0.58, 0.42), pt(0.58, 0.72)], s);
        }
        Icon::Paper => {
            // 2x2 grid icon
            painter.rect_stroke(
                Rect::from_min_max(pt(0.16, 0.16), pt(0.84, 0.84)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x, pt(0.0, 0.16).y), Pos2::new(c.x, pt(0.0, 0.84).y)], s);
            painter.line_segment([Pos2::new(pt(0.16, 0.0).x, c.y), Pos2::new(pt(0.84, 0.0).x, c.y)], s);
        }
        Icon::Send => {
            // Paper plane
            painter.line_segment([pt(0.14, 0.48), pt(0.86, 0.16)], s);
            painter.line_segment([pt(0.86, 0.16), pt(0.62, 0.86)], s);
            painter.line_segment([pt(0.62, 0.86), pt(0.46, 0.56)], s);
            painter.line_segment([pt(0.46, 0.56), pt(0.14, 0.48)], s);
            painter.line_segment([pt(0.46, 0.56), pt(0.86, 0.16)], s);
        }
        Icon::Duplicate => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.32, 0.14), pt(0.86, 0.68)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(pt(0.14, 0.32), pt(0.68, 0.86)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
        }
        Icon::Lock => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.20, 0.46), pt(0.80, 0.88)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([pt(0.32, 0.46), pt(0.32, 0.28)], s);
            painter.line_segment([pt(0.68, 0.46), pt(0.68, 0.28)], s);
            painter.line_segment([pt(0.32, 0.28), pt(0.42, 0.16)], s);
            painter.line_segment([pt(0.42, 0.16), pt(0.58, 0.16)], s);
            painter.line_segment([pt(0.58, 0.16), pt(0.68, 0.28)], s);
            painter.circle_filled(pt(0.50, 0.67), 1.8, col);
        }
        Icon::Unlock => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.20, 0.46), pt(0.80, 0.88)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([pt(0.32, 0.46), pt(0.32, 0.26)], s);
            painter.line_segment([pt(0.32, 0.26), pt(0.42, 0.14)], s);
            painter.line_segment([pt(0.42, 0.14), pt(0.62, 0.14)], s);
            painter.line_segment([pt(0.62, 0.14), pt(0.72, 0.24)], s);
            painter.circle_filled(pt(0.50, 0.67), 1.8, col);
        }
        Icon::FlipH => {
            // Vertical mirror axis + opposing triangles
            painter.line_segment([pt(0.50, 0.12), pt(0.50, 0.88)], s);
            painter.line_segment([pt(0.14, 0.72), pt(0.38, 0.28)], s);
            painter.line_segment([pt(0.38, 0.28), pt(0.38, 0.72)], s);
            painter.line_segment([pt(0.38, 0.72), pt(0.14, 0.72)], s);
            painter.line_segment([pt(0.86, 0.72), pt(0.62, 0.28)], s);
            painter.line_segment([pt(0.62, 0.28), pt(0.62, 0.72)], s);
            painter.line_segment([pt(0.62, 0.72), pt(0.86, 0.72)], s);
        }
    }
}
