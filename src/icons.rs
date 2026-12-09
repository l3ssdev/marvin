use eframe::egui::{self, pos2, vec2, Color32, Painter, Pos2, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Sidebar,
    Min,
    Max,
    Close,
    Plus,
    Search,
    Settings,
    Trash,
    Globe,
    Terminal,
    Spark,
    Code,
    Send,
    Stop,
    Copy,
    Check,
    Download,
}

/// Vector icons drawn with the painter, so they never depend on installed fonts.
pub fn draw_icon(p: &Painter, icon: Icon, c: Pos2, col: Color32) {
    let st = Stroke::new(1.5, col);
    let line = |a: Pos2, b: Pos2| {
        p.line_segment([a, b], st);
    };
    let poly = |pts: Vec<Pos2>, closed: bool| {
        p.add(if closed { Shape::closed_line(pts, st) } else { Shape::line(pts, st) });
    };
    let o = |x: f32, y: f32| c + vec2(x, y);
    match icon {
        Icon::Sidebar => {
            let r = egui::Rect::from_center_size(c, vec2(15.0, 12.0));
            p.rect_stroke(r, 3, st, StrokeKind::Inside);
            line(pos2(r.left() + 5.5, r.top()), pos2(r.left() + 5.5, r.bottom()));
        }
        Icon::Copy => {
            p.rect_stroke(egui::Rect::from_center_size(o(1.5, 1.5), vec2(9.0, 9.0)), 2, st, StrokeKind::Inside);
            poly(vec![o(-3.0, 3.0), o(-5.5, 3.0), o(-5.5, -5.5), o(3.0, -5.5), o(3.0, -3.0)], false);
        }
        Icon::Download => {
            line(o(0.0, -6.0), o(0.0, 3.5));
            poly(vec![o(-4.0, -0.5), o(0.0, 3.5), o(4.0, -0.5)], false);
            poly(vec![o(-6.0, 3.0), o(-6.0, 6.5), o(6.0, 6.5), o(6.0, 3.0)], false);
        }
        Icon::Check => poly(vec![o(-5.0, 0.5), o(-1.5, 4.0), o(5.5, -4.0)], false),
        Icon::Min => line(o(-5.0, 3.0), o(5.0, 3.0)),
        Icon::Max => {
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(10.0, 10.0)), 1, st, StrokeKind::Inside);
        }
        Icon::Close => {
            line(o(-5.0, -5.0), o(5.0, 5.0));
            line(o(-5.0, 5.0), o(5.0, -5.0));
        }
        Icon::Plus => {
            line(o(-6.0, 0.0), o(6.0, 0.0));
            line(o(0.0, -6.0), o(0.0, 6.0));
        }
        Icon::Search => {
            p.circle_stroke(o(-1.5, -1.5), 5.0, st);
            line(o(2.5, 2.5), o(6.5, 6.5));
        }
        Icon::Settings => {
            p.circle_stroke(c, 2.8, st);
            p.circle_stroke(c, 5.5, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                line(c + d * 5.5, c + d * 8.0);
            }
        }
        Icon::Trash => {
            line(o(-6.0, -3.5), o(6.0, -3.5));
            poly(vec![o(-2.0, -3.5), o(-2.0, -6.0), o(2.0, -6.0), o(2.0, -3.5)], false);
            poly(vec![o(-4.5, -3.5), o(-3.8, 6.5), o(3.8, 6.5), o(4.5, -3.5)], false);
        }
        Icon::Globe => {
            p.circle_stroke(c, 7.0, st);
            line(o(-7.0, 0.0), o(7.0, 0.0));
            let pts = (0..24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    o(a.cos() * 3.2, a.sin() * 7.0)
                })
                .collect();
            poly(pts, true);
        }
        Icon::Terminal => {
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(16.0, 13.0)), 3, st, StrokeKind::Inside);
            poly(vec![o(-4.5, -2.5), o(-1.5, 0.0), o(-4.5, 2.5)], false);
            line(o(1.0, 2.5), o(4.5, 2.5));
        }
        Icon::Spark => {
            let r = 8.0;
            let i = 2.4;
            poly(
                vec![o(0.0, -r), o(i, -i), o(r, 0.0), o(i, i), o(0.0, r), o(-i, i), o(-r, 0.0), o(-i, -i)],
                true,
            );
        }
        Icon::Code => {
            poly(vec![o(-2.5, -5.5), o(-7.0, 0.0), o(-2.5, 5.5)], false);
            poly(vec![o(2.5, -5.5), o(7.0, 0.0), o(2.5, 5.5)], false);
            line(o(1.2, -6.5), o(-1.2, 6.5));
        }
        Icon::Send => {
            let st = Stroke::new(2.0, col);
            p.line_segment([o(0.0, 6.0), o(0.0, -6.0)], st);
            p.line_segment([o(-5.5, -1.0), o(0.0, -6.5)], st);
            p.line_segment([o(5.5, -1.0), o(0.0, -6.5)], st);
        }
        Icon::Stop => {
            p.rect_filled(egui::Rect::from_center_size(c, vec2(10.0, 10.0)), 2, col);
        }
    }
}
