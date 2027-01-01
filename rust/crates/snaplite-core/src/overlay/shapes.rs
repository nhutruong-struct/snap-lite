//! What the user draws. Coordinates are image pixels.

use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, PointF, Rect};
use crate::pixels::{Bitmap, Surface};
use crate::text::{self, Font};

pub const GREEN: u32 = 0xFF34_C759;
pub const RED: u32 = 0xFFFF_3B30;

/// What is put down with a click to say that something is right or wrong. Each has a colour of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Tick,
    Cross,
}

/// What is stretched from one point to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Line,
    Arrow,
    Box,
    Ellipse,
    /// Large blocks of the average colour, to hide sensitive content.
    Pixelate {
        block: i32,
    },
}

#[derive(Clone, Debug)]
pub enum Shape {
    /// Freehand; with a translucent colour it is the highlighter.
    Stroke {
        points: Vec<Point>,
        color: u32,
        width: f32,
    },
    Stretched {
        form: Form,
        from: Point,
        to: Point,
        color: u32,
        width: f32,
    },
    /// A number in a filled circle, to point out one step after the other.
    Step {
        center: Point,
        number: i32,
        color: u32,
        radius: f32,
    },
    /// `size` is how far it reaches to every side.
    Mark {
        center: Point,
        sign: Sign,
        size: f32,
    },
    Text {
        position: Point,
        text: String,
        color: u32,
        size: i32,
    },
}

impl Shape {
    pub fn stroke(start: Point, color: u32, width: f32) -> Self {
        Self::Stroke { points: vec![start], color, width }
    }

    pub fn stretched(form: Form, start: Point, color: u32, width: f32) -> Self {
        Self::Stretched { form, from: start, to: start, color, width }
    }

    /// Every pixel the shape can touch.
    pub fn bounds(&self) -> Rect {
        match self {
            Self::Stroke { points, width, .. } => around(points, *width),
            Self::Stretched { form, from, to, width, .. } => {
                let reach = match form {
                    Form::Pixelate { .. } => return Rect::spanning(*from, *to),
                    Form::Arrow => head_length(*width) * HEAD_HALF,
                    _ => width / 2.0,
                };
                Rect::spanning(*from, *to).inflate(reach as i32 + 2)
            }
            Self::Step { center, radius, .. } => Rect::at(*center).inflate((radius + ring_width(*radius) / 2.0) as i32 + 4),
            Self::Mark { center, size, .. } => Rect::at(*center).inflate((size + mark_width(*size) / 2.0 + ring_width(*size)) as i32 + 2),
            Self::Text { position, text, size, .. } => {
                let (w, h) = text::measure(text, Font::typed(*size));
                Rect::from_size(position.x, position.y, w, h).inflate(size / 4 + 2)
            }
        }
    }

    /// The same pixels as [`Self::bounds`], in a few rectangles: the four sides of a large box, whose middle it does not touch.
    pub fn parts(&self) -> Vec<Rect> {
        let r = self.bounds();
        if let Self::Stretched { form: Form::Box, width, .. } = self {
            let side = 2 * ((width / 2.0) as i32 + 3);
            if r.width() > 4 * side && r.height() > 4 * side {
                let middle = Rect { t: r.t + side, b: r.b - side, ..r };
                return vec![
                    Rect { b: r.t + side, ..r },
                    Rect { t: r.b - side, ..r },
                    Rect { r: r.l + side, ..middle },
                    Rect { l: r.r - side, ..middle },
                ];
            }
        }
        vec![r]
    }

    /// Follows the mouse while the button is down. Returns the area that has to be repainted.
    ///
    /// `constrain` snaps lines to 45° and makes boxes square.
    pub fn drag_to(&mut self, p: Point, constrain: bool) -> Rect {
        if let Self::Stroke { points, width, .. } = self {
            if points.last() == Some(&p) {
                return Rect::default();
            }
            points.push(p);
            // The curve near the end is reshaped by the new point, never further back than this.
            return around(&points[points.len().saturating_sub(4)..], *width);
        }
        let before = self.bounds();
        match self {
            Self::Stretched { form, from, to, .. } => {
                *to = match form {
                    _ if !constrain => p,
                    Form::Line | Form::Arrow => snap_angle(*from, p),
                    _ => snap_square(*from, p),
                }
            }
            Self::Step { center, .. } | Self::Mark { center, .. } => *center = p,
            Self::Stroke { .. } | Self::Text { .. } => {}
        }
        before.union(self.bounds())
    }

    /// Whether a click without a drag leaves something useful: a dot with the pen, a number or a mark.
    pub fn is_worth_keeping(&self) -> bool {
        match self {
            Self::Stretched { from, to, .. } => (to.x - from.x).abs() > 2 || (to.y - from.y).abs() > 2,
            _ => true,
        }
    }

    /// Whether it was stretched to a point, such as an arrow with its tip there.
    pub fn ends_at(&self, p: Point) -> bool {
        matches!(self, Self::Stretched { to, .. } if *to == p) && self.is_worth_keeping()
    }

    /// Moves all of it.
    pub fn offset(&mut self, dx: i32, dy: i32) {
        let by = |p: &mut Point| *p = Point::new(p.x + dx, p.y + dy);
        match self {
            Self::Stroke { points, .. } => points.iter_mut().for_each(by),
            Self::Stretched { from, to, .. } => {
                by(from);
                by(to);
            }
            Self::Step { center, .. } | Self::Mark { center, .. } => by(center),
            Self::Text { position, .. } => by(position),
        }
    }

    /// Whether a point is on what is drawn, or within `tolerance` of it. A box or an ellipse is hit at its line, not in the
    /// empty middle; what is filled, anywhere.
    pub fn hit(&self, p: Point, tolerance: f32) -> bool {
        let q = PointF::from(p);
        match self {
            Self::Stroke { points, width, .. } => {
                let reach = width / 2.0 + tolerance;
                match points.as_slice() {
                    [one] => distance(q, PointF::from(*one)) <= reach,
                    _ => points.windows(2).any(|pair| to_segment(q, pair[0].into(), pair[1].into()) <= reach),
                }
            }
            Self::Stretched { form, from, to, width, .. } => {
                let (a, b, reach) = (PointF::from(*from), PointF::from(*to), width / 2.0 + tolerance);
                let (l, t) = (a.x.min(b.x), a.y.min(b.y));
                let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
                match form {
                    Form::Line => to_segment(q, a, b) <= reach,
                    Form::Arrow => to_segment(q, a, b) <= reach || in_triangle(q, &arrow_head(*from, *to, *width), tolerance),
                    Form::Box => to_box(q, l, t, w, h) <= reach,
                    Form::Ellipse => to_ellipse(q, l + w / 2.0, t + h / 2.0, w / 2.0, h / 2.0) <= reach,
                    Form::Pixelate { .. } => Rect::spanning(*from, *to).inflate(tolerance as i32).contains(p),
                }
            }
            Self::Step { center, radius, .. } => distance(q, PointF::from(*center)) <= radius + ring_width(*radius) / 2.0 + tolerance,
            Self::Mark { center, size, .. } => {
                let reach = size + tolerance;
                (p.x - center.x).abs() as f32 <= reach && (p.y - center.y).abs() as f32 <= reach
            }
            Self::Text { position, text, size, .. } => {
                let (w, h) = text::measure(text, Font::typed(*size));
                Rect::from_size(position.x, position.y, w, h).inflate(tolerance as i32).contains(p)
            }
        }
    }

    /// `image` is what the pixels to hide are read from. Without one they are read from the surface itself, which then has to
    /// show the whole shape.
    pub fn draw(&self, s: &mut Surface, image: Option<&Bitmap>) {
        if s.area().is_empty() {
            return;
        }
        match self {
            Self::Stroke { points, color, width } => draw_stroke(s, points, *color, *width),
            Self::Stretched { form: Form::Pixelate { block }, .. } => pixelate(s, self.bounds(), *block, image),
            Self::Stretched { form, from, to, color, width } => draw_stretched(s, *form, *from, *to, *color, *width),
            Self::Step { center, number, color, radius } => draw_step(s, *center, *number, *color, *radius),
            Self::Mark { center, sign, size } => draw_mark(s, *center, *sign, *size),
            Self::Text { position, text, color, size } => text::draw(s, text, position.x, position.y, Font::typed(*size), *color),
        }
    }
}

fn around(points: &[Point], width: f32) -> Rect {
    points.iter().fold(Rect::default(), |all, p| all.union(Rect::at(*p))).inflate((width / 2.0) as i32 + 2)
}

fn snap_angle(from: Point, p: Point) -> Point {
    let (dx, dy) = ((p.x - from.x) as f64, (p.y - from.y) as f64);
    let step = std::f64::consts::FRAC_PI_4;
    let (sin, cos) = ((dy.atan2(dx) / step).round() * step).sin_cos();
    let length = dx.hypot(dy);
    Point::new(from.x + (cos * length).round() as i32, from.y + (sin * length).round() as i32)
}

fn snap_square(from: Point, p: Point) -> Point {
    let (dx, dy) = (p.x - from.x, p.y - from.y);
    let side = dx.abs().max(dy.abs());
    Point::new(from.x + if dx < 0 { -side } else { side }, from.y + if dy < 0 { -side } else { side })
}

/// Curves through the middles between the points: smooth, and never outside the box around the points.
fn draw_stroke(s: &mut Surface, points: &[Point], color: u32, width: f32) {
    let mut g = Canvas::new(s, Align::Middles);
    if let [p] = points {
        g.fill_ellipse(color, p.x as f32 - width / 2.0, p.y as f32 - width / 2.0, width, width);
        return;
    }
    let mut from = PointF::from(points[0]);
    let mut curve = Vec::with_capacity(1 + 3 * points.len());
    curve.push(from);
    let mut add = |control: PointF, to: PointF| {
        let near = |p: PointF| PointF::new(p.x + (control.x - p.x) * 2.0 / 3.0, p.y + (control.y - p.y) * 2.0 / 3.0);
        curve.extend([near(from), near(to), to]);
        from = to;
    };
    for pair in points.windows(2) {
        let (a, b) = (PointF::from(pair[0]), PointF::from(pair[1]));
        add(a, PointF::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
    }
    let last = PointF::from(points[points.len() - 1]);
    add(last, last);
    g.beziers(color, width, &curve);
}

/// Half the width of the head of an arrow, for a length of 1: its tip has 30°, so it looks sharp.
pub const HEAD_HALF: f32 = 0.268;

fn head_length(width: f32) -> f32 {
    (width * 6.0).max(20.0)
}

fn draw_stretched(s: &mut Surface, form: Form, from: Point, to: Point, color: u32, width: f32) {
    let mut g = Canvas::new(s, Align::Middles);
    let (x, y) = (from.x.min(to.x) as f32, from.y.min(to.y) as f32);
    let (dx, dy) = ((to.x - from.x) as f32, (to.y - from.y) as f32);
    let length = dx.hypot(dy);
    match form {
        Form::Box => g.rectangle(color, width, x, y, dx.abs(), dy.abs()),
        Form::Ellipse => g.ellipse(color, width, x, y, dx.abs(), dy.abs()),
        Form::Arrow if length >= 1.0 => {
            let (ux, uy) = (dx / length, dy / length);
            let head = head_length(width).min(length);
            let (bx, by) = (to.x as f32 - ux * head, to.y as f32 - uy * head);
            if length > head {
                g.lines(color, width, &[from.into(), PointF::new(bx + ux * head * 0.3, by + uy * head * 0.3)]);
            }
            g.fill_polygon(color, &arrow_head(from, to, width));
        }
        _ => g.lines(color, width, &[from.into(), to.into()]),
    }
}

/// The tip, then the two corners at the back.
fn arrow_head(from: Point, to: Point, width: f32) -> [PointF; 3] {
    let (dx, dy) = ((to.x - from.x) as f32, (to.y - from.y) as f32);
    let length = dx.hypot(dy).max(1.0);
    let (ux, uy) = (dx / length, dy / length);
    let head = head_length(width).min(length);
    let half = head * HEAD_HALF;
    let (bx, by) = (to.x as f32 - ux * head, to.y as f32 - uy * head);
    [to.into(), PointF::new(bx - uy * half, by + ux * half), PointF::new(bx + uy * half, by - ux * half)]
}

fn distance(a: PointF, b: PointF) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn to_segment(p: PointF, a: PointF, b: PointF) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let along = if length == 0.0 { 0.0 } else { (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0) };
    distance(p, PointF::new(a.x + along * dx, a.y + along * dy))
}

/// To the outline of a rectangle, from inside as from outside.
fn to_box(p: PointF, l: f32, t: f32, w: f32, h: f32) -> f32 {
    let (r, b) = (l + w, t + h);
    let corners = [PointF::new(l, t), PointF::new(r, t), PointF::new(r, b), PointF::new(l, b)];
    (0..4).map(|i| to_segment(p, corners[i], corners[(i + 1) % 4])).fold(f32::MAX, f32::min)
}

/// To the outline of an ellipse, as a polygon of many sides: off by less than two pixels on the largest screens.
fn to_ellipse(p: PointF, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    const SIDES: usize = 96;
    let at = |i: usize| {
        let (sin, cos) = (i as f32 * std::f32::consts::TAU / SIDES as f32).sin_cos();
        PointF::new(cx + rx * cos, cy + ry * sin)
    };
    (0..SIDES).map(|i| to_segment(p, at(i), at(i + 1))).fold(f32::MAX, f32::min)
}

fn in_triangle(p: PointF, corners: &[PointF; 3], tolerance: f32) -> bool {
    let side = |a: PointF, b: PointF| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let [a, b, c] = *corners;
    let signs = [side(a, b), side(b, c), side(c, a)];
    let inside = signs.iter().all(|&s| s >= 0.0) || signs.iter().all(|&s| s <= 0.0);
    inside || (0..3).any(|i| to_segment(p, corners[i], corners[(i + 1) % 3]) <= tolerance)
}

fn ring_width(radius: f32) -> f32 {
    (radius / 9.0).max(1.5)
}

fn draw_step(s: &mut Surface, center: Point, number: i32, color: u32, radius: f32) {
    // White on most colours, dark on the light ones.
    let (red, green, blue) = (color >> 16 & 255, color >> 8 & 255, color & 255);
    let ink = if red * 299 + green * 587 + blue * 114 > 170_000 { 0xFF1B_1E24 } else { 0xFFFF_FFFF };
    let (x, y, d) = (center.x as f32 - radius, center.y as f32 - radius, 2.0 * radius);
    let mut g = Canvas::new(s, Align::Middles);
    g.fill_ellipse(color, x, y, d, d);
    g.ellipse(ink, ring_width(radius), x, y, d, d);
    let digits = number.to_string();
    let font = Font::typed((radius * if number < 10 { 1.2 } else { 1.0 }) as i32);
    text::draw(s, &digits, center.x - text::width(&digits, font) / 2, text::centre(center.y, 0, font), font, ink);
}

fn mark_width(size: f32) -> f32 {
    size * 0.36
}

/// In a thin white edge, so that it stands out from a picture of any colour.
fn draw_mark(s: &mut Surface, center: Point, sign: Sign, size: f32) {
    let p = |x: f32, y: f32| PointF::new(center.x as f32 + x * size, center.y as f32 + y * size);
    let (color, lines) = match sign {
        Sign::Tick => (GREEN, vec![vec![p(-0.95, 0.1), p(-0.3, 0.75), p(0.95, -0.75)]]),
        Sign::Cross => (RED, vec![vec![p(-0.75, -0.75), p(0.75, 0.75)], vec![p(0.75, -0.75), p(-0.75, 0.75)]]),
    };
    let width = mark_width(size);
    let mut g = Canvas::new(s, Align::Middles);
    for (ink, width) in [(0xFFFF_FFFF, width + 2.0 * ring_width(size)), (color, width)] {
        lines.iter().for_each(|line| g.lines(ink, width, line));
    }
}

fn pixelate(s: &mut Surface, bounds: Rect, block: i32, image: Option<&Bitmap>) {
    let area = bounds.intersect(image.map_or(s.area(), Bitmap::bounds));
    let visible = area.intersect(s.area());
    // Blocks sit on a fixed grid so they do not crawl while the area is being dragged.
    for y in (visible.t / block * block..visible.b).step_by(block as usize) {
        for x in (visible.l / block * block..visible.r).step_by(block as usize) {
            let cell = Rect::from_size(x, y, block, block).intersect(area);
            if cell.is_empty() {
                continue;
            }
            let color = match image {
                Some(image) => average((cell.t..cell.b).flat_map(|y| image.row(cell.l, y, cell.width()))),
                None => {
                    let mut pixels = Vec::with_capacity((block * block) as usize);
                    (cell.t..cell.b).for_each(|y| pixels.extend_from_slice(s.row(cell.l, y, cell.width())));
                    average(pixels.iter())
                }
            };
            s.fill(cell, color);
        }
    }
}

fn average<'a>(pixels: impl Iterator<Item = &'a u32>) -> u32 {
    let (mut red, mut green, mut blue, mut count) = (0, 0, 0, 0);
    for p in pixels {
        red += p >> 16 & 255;
        green += p >> 8 & 255;
        blue += p & 255;
        count += 1;
    }
    (red / count) << 16 | (green / count) << 8 | (blue / count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a shape draws outside its bounds is cut off in the picture, and stays on the screen while it is dragged.
    #[test]
    fn no_shape_reaches_beyond_its_bounds() {
        const PAPER: u32 = 0x0080_8080;
        const COLOR: u32 = 0xFFFF_0000; // steps have a white edge
        for scale in [1.0, 1.5, 3.0] {
            let width = 20.0 * scale; // the widest there is
            let start = Point::new(400, 300);
            let mut stroke = Shape::stroke(start, COLOR, width);
            stroke.drag_to(Point::new(500, 350), false);
            stroke.drag_to(Point::new(420, 420), false);
            let mut shapes = vec![
                stroke,
                Shape::Text { position: start, text: "Ậg|".into(), color: COLOR, size: (88.0 * scale) as i32 },
                Shape::Step { center: start, number: 12, color: COLOR, radius: 39.0 * scale },
                Shape::Mark { center: start, sign: Sign::Tick, size: 49.0 * scale },
                Shape::Mark { center: start, sign: Sign::Cross, size: 9.0 * scale },
            ];
            for form in [Form::Line, Form::Arrow, Form::Box, Form::Ellipse] {
                let mut shape = Shape::stretched(form, start, COLOR, width);
                shape.drag_to(Point::new(560, 420), false);
                shapes.push(shape);
            }
            for shape in shapes {
                let mut picture = Bitmap::new(1100, 900);
                picture.fill(PAPER);
                shape.draw(&mut picture.surface(), None);
                let touched = picture
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| **p != PAPER)
                    .fold(Rect::default(), |all, (i, _)| all.union(Rect::at(Point::new(i as i32 % 1100, i as i32 / 1100))));
                assert!(!touched.is_empty() && shape.bounds().contains_rect(touched), "{touched:?} is outside of {shape:?}");
                let parts = shape.parts();
                let outside = picture.iter().enumerate().find(|(i, p)| {
                    let at = Point::new(*i as i32 % 1100, *i as i32 / 1100);
                    **p != PAPER && !parts.iter().any(|r| r.contains(at))
                });
                assert!(outside.is_none(), "{outside:?} is in none of {parts:?} of {shape:?}");
            }
        }
    }

    #[test]
    fn a_mark_is_hit_on_what_is_drawn_and_a_little_around_it() {
        let stretched = |form: Form, to: Point| {
            let mut shape = Shape::stretched(form, Point::new(100, 100), COLOR, 4.0);
            shape.drag_to(to, false);
            shape
        };
        const COLOR: u32 = 0xFFFF_0000;
        let mut stroke = Shape::stroke(Point::new(100, 100), COLOR, 4.0);
        stroke.drag_to(Point::new(200, 100), false);
        stroke.drag_to(Point::new(200, 200), false);
        let text = Shape::Text { position: Point::new(100, 100), text: "Note".into(), color: COLOR, size: 30 };
        let (w, h) = text::measure("Note", Font::typed(30));
        let cases = [
            (stretched(Form::Line, Point::new(300, 100)), vec![(200, 100), (200, 106), (300, 101)], vec![(200, 110), (310, 100)]),
            (stretched(Form::Box, Point::new(300, 200)), vec![(100, 150), (200, 205), (299, 199)], vec![(200, 150), (90, 150), (200, 212)]),
            (
                stretched(Form::Ellipse, Point::new(300, 200)),
                vec![(100, 150), (200, 100), (300, 152)],
                vec![(200, 150), (110, 110), (200, 90)],
            ),
            (stretched(Form::Arrow, Point::new(300, 100)), vec![(150, 100), (295, 105), (285, 108)], vec![(150, 110), (310, 100)]),
            (stretched(Form::Pixelate { block: 10 }, Point::new(300, 200)), vec![(200, 150), (100, 100), (303, 203)], vec![(310, 150)]),
            (stroke, vec![(150, 103), (200, 150), (100, 100)], vec![(150, 150), (210, 100)]),
            (
                Shape::Step { center: Point::new(100, 100), number: 1, color: COLOR, radius: 20.0 },
                vec![(100, 100), (118, 110)],
                vec![(125, 125)],
            ),
            (Shape::Mark { center: Point::new(100, 100), sign: Sign::Tick, size: 20.0 }, vec![(100, 100), (80, 120)], vec![(130, 100)]),
            (text, vec![(100, 100), (100 + w - 1, 100 + h - 1)], vec![(100 + w + 8, 100), (100, 90)]),
        ];
        for (shape, on, off) in cases {
            for (x, y) in on {
                assert!(shape.hit(Point::new(x, y), 4.0), "({x}, {y}) is on {shape:?}");
            }
            for (x, y) in off {
                assert!(!shape.hit(Point::new(x, y), 4.0), "({x}, {y}) is not on {shape:?}");
            }
        }
    }

    #[test]
    fn the_tip_of_an_arrow_is_sharp() {
        for (to, width) in [(Point::new(400, 100), 3.0), (Point::new(20, 300), 6.0), (Point::new(104, 103), 12.0)] {
            let [tip, a, b] = arrow_head(Point::new(100, 100), to, width);
            let angle = |p: PointF| (p.y - tip.y).atan2(p.x - tip.x).to_degrees();
            let between = (angle(a) - angle(b)).abs();
            assert!((29.0..31.0).contains(&between.min(360.0 - between)), "{between}");
        }
    }

    #[test]
    fn shift_makes_lines_straight_and_boxes_square() {
        let start = Point::new(100, 100);
        for (form, to, expected) in [
            (Form::Line, Point::new(200, 108), Point::new(200, 100)),
            (Form::Arrow, Point::new(30, 40), Point::new(35, 35)),
            (Form::Box, Point::new(150, 80), Point::new(150, 50)),
            (Form::Ellipse, Point::new(90, 170), Point::new(30, 170)),
        ] {
            let mut shape = Shape::stretched(form, start, 0, 3.0);
            shape.drag_to(to, true);
            assert!(matches!(shape, Shape::Stretched { to, .. } if to == expected), "{shape:?}");
        }
    }
}
