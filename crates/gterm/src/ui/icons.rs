//! Small vector icons drawn with the egui painter. Native, crisp at any
//! DPI, no icon-font dependency. Every icon fits an (approximately)
//! square box and strokes with the given color.

use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};

pub const SIZE: f32 = 15.0;

type P = egui::Painter;

fn st(color: Color32, w: f32) -> Stroke {
    Stroke::new(w, color)
}

fn seg(p: &P, a: Pos2, b: Pos2, color: Color32, w: f32) {
    p.add(Shape::line_segment([a, b], st(color, w)));
}

fn circle(p: &P, c: Pos2, r: f32, color: Color32, filled: bool, w: f32) {
    let s = st(color, w);
    p.add(Shape::circle_filled(c, r, if filled { color } else { Color32::TRANSPARENT }));
    if !filled {
        p.add(Shape::circle_stroke(c, r, s));
    }
}

fn rect_icon(p: &P, r: Rect, color: Color32, w: f32, radius: f32) {
    p.add(Shape::rect_stroke(r, radius, st(color, w), egui::StrokeKind::Middle));
}

/// Box centered in `rect`, of the given side length.
fn box_at(rect: Rect, side: f32) -> Rect {
    let c = rect.center();
    Rect::from_center_size(c, Vec2::splat(side))
}

pub fn sidebar_toggle(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    rect_icon(p, r, color, 1.4, 3.0);
    seg(
        p,
        Pos2::new(r.left() + 5.0, r.top() + 2.0),
        Pos2::new(r.left() + 5.0, r.bottom() - 2.0),
        color,
        1.4,
    );
}

pub fn tools(p: &P, rect: Rect, color: Color32) {
    // sliders: three horizontal lines with knobs
    let r = box_at(rect, SIZE);
    for (i, frac) in [0.25, 0.55, 0.85].iter().enumerate() {
        let y = r.top() + r.height() * frac;
        seg(p, Pos2::new(r.left(), y), Pos2::new(r.right(), y), color, 1.4);
        let kx = match i {
            0 => r.left() + r.width() * 0.65,
            1 => r.left() + r.width() * 0.35,
            _ => r.left() + r.width() * 0.7,
        };
        circle(p, Pos2::new(kx, y), 2.2, color, true, 0.0);
    }
}

pub fn search(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let c = Pos2::new(r.left() + r.width() * 0.4, r.top() + r.height() * 0.4);
    circle(p, c, r.height() * 0.3, color, false, 1.4);
    let from = Pos2::new(
        c.x + r.height() * 0.21,
        c.y + r.height() * 0.21,
    );
    let to = Pos2::new(r.right() - 1.0, r.bottom() - 1.0);
    seg(p, from, to, color, 1.6);
}

pub fn plus(p: &P, rect: Rect, color: Color32) {
    let c = rect.center();
    let h = SIZE * 0.5;
    seg(p, Pos2::new(c.x - h, c.y), Pos2::new(c.x + h, c.y), color, 1.6);
    seg(p, Pos2::new(c.x, c.y - h), Pos2::new(c.x, c.y + h), color, 1.6);
}

pub fn filter(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let top_l = Pos2::new(r.left(), r.top() + 1.0);
    let top_r = Pos2::new(r.right(), r.top() + 1.0);
    let mid_l = Pos2::new(r.center().x - 2.5, r.center().y);
    let mid_r = Pos2::new(r.center().x + 2.5, r.center().y);
    let bot_l = Pos2::new(r.center().x - 1.0, r.bottom() - 1.0);
    let bot_r = Pos2::new(r.center().x + 1.0, r.bottom() - 1.0);
    let pts = vec![top_l, top_r, mid_r, bot_r, bot_l, mid_l];
    p.add(Shape::convex_polygon(
        pts,
        color,
        Stroke::NONE,
    ));
}

pub fn terminal(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    rect_icon(p, r, color, 1.4, 3.0);
    // prompt: > and cursor line
    let a = Pos2::new(r.left() + 3.0, r.top() + r.height() * 0.3);
    let b = Pos2::new(r.left() + 5.5, r.center().y);
    let c = Pos2::new(r.left() + 3.0, r.bottom() - r.height() * 0.3);
    seg(p, a, b, color, 1.4);
    seg(p, b, c, color, 1.4);
    seg(
        p,
        Pos2::new(r.left() + 7.5, r.bottom() - r.height() * 0.3),
        Pos2::new(r.right() - 3.0, r.bottom() - r.height() * 0.3),
        color,
        1.4,
    );
}

pub fn folder(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let pts = vec![
        Pos2::new(r.left(), r.top() + 3.0),
        Pos2::new(r.left() + 4.5, r.top() + 3.0),
        Pos2::new(r.left() + 6.5, r.top() + 5.0),
        Pos2::new(r.right(), r.top() + 5.0),
        Pos2::new(r.right(), r.bottom() - 2.0),
        Pos2::new(r.left(), r.bottom() - 2.0),
    ];
    p.add(Shape::convex_polygon(
        pts,
        Color32::TRANSPARENT,
        st(color, 1.4),
    ));
}

pub fn branch(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let main = Pos2::new(r.left() + 3.0, r.top() + 4.0);
    let mid = Pos2::new(r.left() + 3.0, r.center().y);
    let bot = Pos2::new(r.left() + 3.0, r.bottom() - 4.0);
    seg(p, main, bot, color, 1.4);
    circle(p, main, 1.9, color, true, 0.0);
    circle(p, bot, 1.9, color, true, 0.0);
    // fork to the right node
    seg(p, mid, Pos2::new(r.right() - 4.0, r.center().y), color, 1.4);
    circle(p, mid, 1.9, color, true, 0.0);
    circle(
        p,
        Pos2::new(r.right() - 4.0, r.center().y),
        2.2,
        color,
        false,
        1.4,
    );
}

pub fn dots(p: &P, rect: Rect, color: Color32) {
    let c = rect.center();
    for i in -1..=1i32 {
        p.add(Shape::circle_filled(
            Pos2::new(c.x, c.y + i as f32 * 4.2),
            1.7,
            color,
        ));
    }
}

pub fn star(p: &P, rect: Rect, color: Color32, filled: bool) {
    let r = box_at(rect, SIZE);
    let c = r.center();
    let ro = r.width() * 0.48;
    let ri = ro * 0.42;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rad = if i % 2 == 0 { ro } else { ri };
        pts.push(Pos2::new(c.x + ang.cos() * rad, c.y + ang.sin() * rad));
    }
    p.add(Shape::convex_polygon(
        pts,
        if filled { color } else { Color32::TRANSPARENT },
        st(color, 1.2),
    ));
}

pub fn download(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let c = Pos2::new(r.center().x, r.top() + 2.0);
    seg(p, c, Pos2::new(c.x, r.center().y - 1.0), color, 1.5);
    // arrow head
    seg(
        p,
        Pos2::new(c.x - 3.0, r.center().y - 4.0),
        Pos2::new(c.x, r.center().y - 1.0),
        color,
        1.5,
    );
    seg(
        p,
        Pos2::new(c.x + 3.0, r.center().y - 4.0),
        Pos2::new(c.x, r.center().y - 1.0),
        color,
        1.5,
    );
    // tray
    seg(
        p,
        Pos2::new(r.left() + 1.0, r.center().y + 2.0),
        Pos2::new(r.left() + 1.0, r.bottom() - 2.0),
        color,
        1.5,
    );
    seg(
        p,
        Pos2::new(r.right() - 1.0, r.center().y + 2.0),
        Pos2::new(r.right() - 1.0, r.bottom() - 2.0),
        color,
        1.5,
    );
    seg(
        p,
        Pos2::new(r.left() + 1.0, r.bottom() - 2.0),
        Pos2::new(r.right() - 1.0, r.bottom() - 2.0),
        color,
        1.5,
    );
}

pub fn inbox(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    rect_icon(p, r, color, 1.4, 3.0);
    seg(
        p,
        Pos2::new(r.left(), r.center().y),
        Pos2::new(r.left() + 4.0, r.center().y),
        color,
        1.4,
    );
    seg(
        p,
        Pos2::new(r.right() - 4.0, r.center().y),
        Pos2::new(r.right(), r.center().y),
        color,
        1.4,
    );
    seg(
        p,
        Pos2::new(r.left() + 4.0, r.center().y),
        Pos2::new(r.left() + 5.5, r.center().y + 3.0),
        color,
        1.4,
    );
    seg(
        p,
        Pos2::new(r.right() - 4.0, r.center().y),
        Pos2::new(r.right() - 5.5, r.center().y + 3.0),
        color,
        1.4,
    );
    seg(
        p,
        Pos2::new(r.left() + 5.5, r.center().y + 3.0),
        Pos2::new(r.right() - 5.5, r.center().y + 3.0),
        color,
        1.4,
    );
}

pub fn chevron(p: &P, rect: Rect, color: Color32, down: bool) {
    let r = box_at(rect, SIZE);
    let c = r.center();
    let (a, b, cc) = if down {
        (
            Pos2::new(c.x - 3.0, c.y - 2.0),
            Pos2::new(c.x, c.y + 2.0),
            Pos2::new(c.x + 3.0, c.y - 2.0),
        )
    } else {
        (
            Pos2::new(c.x - 2.0, c.y - 3.0),
            Pos2::new(c.x + 2.0, c.y),
            Pos2::new(c.x - 2.0, c.y + 3.0),
        )
    };
    seg(p, a, b, color, 1.4);
    seg(p, b, cc, color, 1.4);
}

pub fn file(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let pts = vec![
        Pos2::new(r.left() + 3.0, r.top() + 1.0),
        Pos2::new(r.right() - 4.0, r.top() + 1.0),
        Pos2::new(r.right() - 1.0, r.top() + 4.0),
        Pos2::new(r.right() - 1.0, r.bottom() - 1.0),
        Pos2::new(r.left() + 3.0, r.bottom() - 1.0),
    ];
    p.add(Shape::convex_polygon(
        pts,
        Color32::TRANSPARENT,
        st(color, 1.3),
    ));
    seg(
        p,
        Pos2::new(r.right() - 4.0, r.top() + 1.0),
        Pos2::new(r.right() - 4.0, r.top() + 4.5),
        color,
        1.3,
    );
}

pub fn arrow_down_bar(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let c = Pos2::new(r.center().x, r.top() + 3.0);
    seg(p, c, Pos2::new(c.x, r.bottom() - 4.0), color, 1.5);
    seg(
        p,
        Pos2::new(c.x - 3.0, r.bottom() - 7.0),
        Pos2::new(c.x, r.bottom() - 4.0),
        color,
        1.5,
    );
    seg(
        p,
        Pos2::new(c.x + 3.0, r.bottom() - 7.0),
        Pos2::new(c.x, r.bottom() - 4.0),
        color,
        1.5,
    );
    seg(
        p,
        Pos2::new(r.left() + 2.0, r.bottom() - 1.5),
        Pos2::new(r.right() - 2.0, r.bottom() - 1.5),
        color,
        1.5,
    );
}

pub fn user(p: &P, rect: Rect, color: Color32) {
    let r = box_at(rect, SIZE);
    let c = r.center();
    circle(p, Pos2::new(c.x, c.y - 3.0), 3.0, color, false, 1.4);
    // shoulders arc
    let pts: Vec<Pos2> = (0..=8)
        .map(|i| {
            let t = i as f32 / 8.0;
            let ang = std::f32::consts::PI * (1.0 - t); // 180°..0°
            let rad = 5.5;
            Pos2::new(c.x - ang.cos() * rad, c.y + 3.0 + ang.sin() * 0.6 + 2.0)
        })
        .collect();
    p.add(Shape::line(pts, st(color, 1.4)));
}

