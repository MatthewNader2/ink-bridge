use eframe::egui::{
    self, Color32, CornerRadius, Frame, Margin, Sense, Stroke as EguiStroke, Vec2,
};

pub const PEN_PALETTE: &[[u8; 4]] = &[
    [20, 24, 38, 255],   // Charcoal Ink (auto-adapts to off-white in Dark mode)
    [37, 99, 235, 255],  // Blue
    [220, 38, 38, 255],  // Red
    [22, 163, 74, 255],  // Green
    [147, 51, 234, 255], // Purple
    [234, 88, 12, 255],  // Orange
    [234, 179, 8, 255],  // Yellow
];

pub fn adapt_ink_for_theme(rgba: [u8; 4], dark: bool) -> [u8; 4] {
    if dark && rgba[0] < 45 && rgba[1] < 45 && rgba[2] < 55 {
        [235, 240, 248, rgba[3]]
    } else {
        rgba
    }
}

pub fn pill_frame(ctx: &egui::Context, dark: bool) -> Frame {
    let (fill, border) = if dark {
        (
            Color32::from_rgba_unmultiplied(34, 40, 52, 244),
            Color32::from_rgb(60, 70, 88),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(255, 255, 255, 244),
            Color32::from_rgb(218, 224, 234),
        )
    };
    Frame::popup(&ctx.style())
        .fill(fill)
        .corner_radius(CornerRadius::same(14))
        .stroke(EguiStroke::new(1.0_f32, border))
        .inner_margin(Margin::symmetric(8, 5))
}

pub fn color_swatch(
    ui: &mut egui::Ui,
    rgba: [u8; 4],
    selected: bool,
    dark: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let painter = ui.painter();
    let center = rect.center();
    let vis = adapt_ink_for_theme(rgba, dark);
    let fill = Color32::from_rgba_unmultiplied(vis[0], vis[1], vis[2], 255);

    if selected {
        let ring = if dark {
            Color32::from_rgb(96, 165, 250)
        } else {
            Color32::from_rgb(37, 99, 235)
        };
        painter.circle_stroke(center, 11.0, EguiStroke::new(2.0_f32, ring));
    }
    let r = if resp.hovered() { 9.0 } else { 7.8 };
    painter.circle_filled(center, r, fill);
    let outline = if dark {
        Color32::from_white_alpha(55)
    } else {
        Color32::from_black_alpha(45)
    };
    painter.circle_stroke(center, r, EguiStroke::new(1.0_f32, outline));
    resp
}

pub fn width_dot(
    ui: &mut egui::Ui,
    dot_radius: f32,
    selected: bool,
    dark: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let painter = ui.painter();
    if selected {
        let bg = if dark {
            Color32::from_rgb(37, 65, 115)
        } else {
            Color32::from_rgb(219, 234, 254)
        };
        painter.rect_filled(rect, CornerRadius::same(6), bg);
    } else if resp.hovered() {
        let bg = if dark {
            Color32::from_rgb(52, 60, 76)
        } else {
            Color32::from_rgb(241, 245, 249)
        };
        painter.rect_filled(rect, CornerRadius::same(6), bg);
    }
    let col = if selected {
        if dark {
            Color32::from_rgb(147, 197, 253)
        } else {
            Color32::from_rgb(29, 78, 216)
        }
    } else if dark {
        Color32::from_rgb(215, 222, 235)
    } else {
        Color32::from_rgb(55, 65, 81)
    };
    painter.circle_filled(rect.center(), dot_radius, col);
    resp
}

pub fn chip_button(ui: &mut egui::Ui, label: &str, selected: bool, dark: bool) -> egui::Response {
    let text_col = if selected {
        if dark {
            Color32::from_rgb(147, 197, 253)
        } else {
            Color32::from_rgb(29, 78, 216)
        }
    } else if dark {
        Color32::from_rgb(215, 222, 235)
    } else {
        Color32::from_rgb(31, 41, 55)
    };
    let fill = if selected {
        if dark {
            Color32::from_rgb(37, 65, 115)
        } else {
            Color32::from_rgb(219, 234, 254)
        }
    } else {
        Color32::TRANSPARENT
    };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.5).color(text_col))
            .fill(fill)
            .corner_radius(CornerRadius::same(7))
            .stroke(EguiStroke::NONE),
    )
}
