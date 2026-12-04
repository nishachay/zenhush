//! Direct pure-vector UI glyphs rendered via `egui::Painter`.
//!
//! Zero embedded SVGs, zero XML parsing, zero GPU texture cache allocations,
//! and sharp edges at every HiDPI scale factor.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IconKind {
    Play,
    Pause,
    Volume,
    Mute,
    Lock,
    Unlock,
    Music,
    Folder,
    Clock,
    Close,
}

pub fn paint_icon(p: &Painter, kind: IconKind, center: Pos2, size_px: f32, color: Color32) {
    let s = size_px / 24.0;
    let pt = |x: f32, y: f32| Pos2::new(center.x + (x - 12.0) * s, center.y + (y - 12.0) * s);
    let sw = (1.9 * s).clamp(1.15, 2.2);
    let stroke = Stroke::new(sw, color);

    let paint_speaker = || {
        p.add(Shape::closed_line(
            vec![
                pt(4.0, 9.0),
                pt(8.5, 9.0),
                pt(13.0, 5.0),
                pt(13.0, 19.0),
                pt(8.5, 15.0),
                pt(4.0, 15.0),
            ],
            stroke,
        ));
    };

    match kind {
        IconKind::Play => {
            p.add(Shape::convex_polygon(
                vec![pt(7.0, 4.5), pt(19.5, 12.0), pt(7.0, 19.5)],
                color,
                Stroke::NONE,
            ));
        }
        IconKind::Pause => {
            p.rect_filled(
                Rect::from_min_max(pt(6.2, 5.0), pt(9.8, 19.0)),
                CornerRadius::same(1),
                color,
            );
            p.rect_filled(
                Rect::from_min_max(pt(14.2, 5.0), pt(17.8, 19.0)),
                CornerRadius::same(1),
                color,
            );
        }
        IconKind::Volume => {
            paint_speaker();
            p.line_segment([pt(16.2, 9.2), pt(17.4, 12.0)], stroke);
            p.line_segment([pt(17.4, 12.0), pt(16.2, 14.8)], stroke);
            p.line_segment([pt(19.2, 7.0), pt(21.0, 12.0)], stroke);
            p.line_segment([pt(21.0, 12.0), pt(19.2, 17.0)], stroke);
        }
        IconKind::Mute => {
            paint_speaker();
            p.line_segment([pt(16.5, 9.2), pt(21.5, 14.2)], stroke);
            p.line_segment([pt(21.5, 9.2), pt(16.5, 14.2)], stroke);
        }
        IconKind::Lock => {
            p.rect_stroke(
                Rect::from_min_max(pt(5.0, 11.0), pt(19.0, 20.5)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            p.line_segment([pt(8.0, 11.0), pt(8.0, 7.5)], stroke);
            p.line_segment([pt(8.0, 7.5), pt(10.0, 5.0)], stroke);
            p.line_segment([pt(10.0, 5.0), pt(14.0, 5.0)], stroke);
            p.line_segment([pt(14.0, 5.0), pt(16.0, 7.5)], stroke);
            p.line_segment([pt(16.0, 7.5), pt(16.0, 11.0)], stroke);
        }
        IconKind::Unlock => {
            p.rect_stroke(
                Rect::from_min_max(pt(5.0, 11.0), pt(19.0, 20.5)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            p.line_segment([pt(8.0, 11.0), pt(8.0, 7.5)], stroke);
            p.line_segment([pt(8.0, 7.5), pt(10.0, 5.0)], stroke);
            p.line_segment([pt(10.0, 5.0), pt(14.0, 5.0)], stroke);
            p.line_segment([pt(14.0, 5.0), pt(15.8, 7.0)], stroke);
        }
        IconKind::Music => {
            p.line_segment([pt(9.5, 17.5), pt(9.5, 5.5)], stroke);
            p.line_segment([pt(9.5, 5.5), pt(19.5, 4.0)], stroke);
            p.line_segment([pt(19.5, 4.0), pt(19.5, 15.5)], stroke);
            p.circle_stroke(pt(7.2, 17.8), 2.5 * s, stroke);
            p.circle_stroke(pt(17.2, 15.8), 2.5 * s, stroke);
        }
        IconKind::Folder => {
            p.rect_stroke(
                Rect::from_min_size(pt(3.5, 7.5), Vec2::new(17.0 * s, 11.5 * s)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            p.line_segment([pt(4.5, 7.5), pt(10.0, 5.2)], stroke);
        }
        IconKind::Clock => {
            p.circle_stroke(center + Vec2::new(0.0, 0.5 * s), 8.2 * s, stroke);
            p.line_segment([pt(12.0, 12.5), pt(12.0, 8.2)], stroke);
            p.line_segment([pt(12.0, 12.5), pt(15.5, 14.3)], stroke);
            p.line_segment([pt(9.0, 2.2), pt(15.0, 2.2)], stroke);
        }
        IconKind::Close => {
            p.line_segment([pt(6.5, 6.5), pt(17.5, 17.5)], stroke);
            p.line_segment([pt(17.5, 6.5), pt(6.5, 17.5)], stroke);
        }
    }
}
