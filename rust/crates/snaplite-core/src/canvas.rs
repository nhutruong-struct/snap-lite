//! Smooth drawing onto a [`Surface`] in image coordinates. Colours are 0xAARRGGBB.

use tiny_skia_path::{LineCap, LineJoin, Path, PathBuilder, PathSegment, Point as PathPoint, Stroke};

use crate::geometry::{PointF, Rect};
use crate::pixels::Surface;
use crate::raster::Raster;

/// What whole numbers mean as coordinates.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// The edges between pixels: for controls.
    Edges,
    /// The middles of pixels: for what follows the mouse.
    Middles,
}

pub struct Canvas<'s, 'p> {
    surface: &'s mut Surface<'p>,
    raster: Raster,
    shift: f32,
}

impl<'s, 'p> Canvas<'s, 'p> {
    pub fn new(surface: &'s mut Surface<'p>, align: Align) -> Self {
        let raster = Raster::new(surface.area());
        Self { surface, raster, shift: if align == Align::Middles { 0.5 } else { 0.0 } }
    }

    /// Whether anything drawn within a rectangle can be seen.
    pub fn shows(&self, r: Rect) -> bool {
        r.intersects(self.surface.area())
    }

    fn fill_path(&mut self, path: Option<Path>, color: u32) {
        let Some(path) = path else { return };
        let (bounds, area) = (path.bounds(), self.surface.area());
        let outside = |low: f32, high: f32, from: i32, to: i32| high + self.shift < from as f32 || low + self.shift > to as f32;
        if area.is_empty()
            || outside(bounds.left(), bounds.right(), area.l, area.r)
            || outside(bounds.top(), bounds.bottom(), area.t, area.b)
        {
            return;
        }
        flatten(&path, self.shift, |a, b| self.raster.line(a, b));
        self.raster.paint(self.surface, color);
    }

    fn stroke_path(&mut self, path: Option<Path>, color: u32, stroke: &Stroke) {
        // Twice as exact as a pixel needs, because the edge is smoothed.
        self.fill_path(path.and_then(|p| p.stroke(stroke, 2.0)), color);
    }

    /// Connected lines with round ends and corners.
    pub fn lines(&mut self, color: u32, width: f32, points: &[PointF]) {
        self.stroke_path(polyline(points, false), color, &round(width));
    }

    /// Curves with round ends: a first point, then two control points and an end for each curve.
    pub fn beziers(&mut self, color: u32, width: f32, points: &[PointF]) {
        let mut path = PathBuilder::new();
        path.move_to(points[0].x, points[0].y);
        for [a, b, end] in points[1..].as_chunks().0 {
            path.cubic_to(a.x, a.y, b.x, b.y, end.x, end.y);
        }
        self.stroke_path(path.finish(), color, &round(width));
    }

    pub fn polygon(&mut self, color: u32, width: f32, points: &[PointF]) {
        self.stroke_path(polyline(points, true), color, &round(width));
    }

    pub fn fill_polygon(&mut self, color: u32, points: &[PointF]) {
        self.fill_path(polyline(points, true), color);
    }

    pub fn rectangle(&mut self, color: u32, width: f32, x: f32, y: f32, w: f32, h: f32) {
        let corners = [PointF::new(x, y), PointF::new(x + w, y), PointF::new(x + w, y + h), PointF::new(x, y + h)];
        self.stroke_path(polyline(&corners, true), color, &plain(width));
    }

    /// Part of an ellipse with round ends. Angles in degrees, clockwise from the right.
    pub fn arc(&mut self, color: u32, width: f32, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) {
        let mut path = PathBuilder::new();
        add_arc(&mut path, x, y, w, h, start, sweep);
        self.stroke_path(path.finish(), color, &round(width));
    }

    pub fn ellipse(&mut self, color: u32, width: f32, x: f32, y: f32, w: f32, h: f32) {
        self.stroke_path(oval(x, y, w, h), color, &round(width));
    }

    pub fn fill_ellipse(&mut self, color: u32, x: f32, y: f32, w: f32, h: f32) {
        self.fill_path(oval(x, y, w, h), color);
    }

    /// The outline of a rectangle with rounded corners.
    pub fn round_frame(&mut self, color: u32, width: f32, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        self.stroke_path(rounded(x, y, x + w, y + h, radius), color, &plain(width));
    }

    pub fn round_rect(&mut self, r: Rect, radius: f32, fill: u32) {
        self.fill_path(rounded(r.l as f32, r.t as f32, r.r as f32, r.b as f32, radius), fill);
    }

    /// With a line of one pixel along its inside.
    pub fn bordered_rect(&mut self, r: Rect, radius: f32, fill: u32, border: u32) {
        let path = rounded(r.l as f32 + 0.5, r.t as f32 + 0.5, r.r as f32 - 0.5, r.b as f32 - 0.5, radius);
        self.fill_path(path.clone(), fill);
        self.stroke_path(path, border, &plain(1.0));
    }
}

fn round(width: f32) -> Stroke {
    Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }
}

fn plain(width: f32) -> Stroke {
    Stroke { width, ..Stroke::default() }
}

fn polyline(points: &[PointF], closed: bool) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.move_to(points[0].x, points[0].y);
    for p in &points[1..] {
        path.line_to(p.x, p.y);
    }
    if closed {
        path.close();
    }
    path.finish()
}

fn oval(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    let mut path = PathBuilder::new();
    add_arc(&mut path, x, y, w, h, 0.0, 360.0);
    path.close();
    path.finish()
}

fn rounded(l: f32, t: f32, r: f32, b: f32, radius: f32) -> Option<Path> {
    let d = (radius * 2.0).min((r - l).min(b - t));
    let mut path = PathBuilder::new();
    add_arc(&mut path, l, t, d, d, 180.0, 90.0);
    add_arc(&mut path, r - d, t, d, d, 270.0, 90.0);
    add_arc(&mut path, r - d, b - d, d, d, 0.0, 90.0);
    add_arc(&mut path, l, b - d, d, d, 90.0, 90.0);
    path.close();
    path.finish()
}

/// Adds part of the ellipse in a rectangle, with a line to it if something is in the path already.
fn add_arc(path: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) {
    let (rx, ry) = (w / 2.0, h / 2.0);
    let (cx, cy) = (x + rx, y + ry);
    // A cubic curve follows a quarter of an ellipse to 0.03 % of its radius.
    let parts = (sweep.abs() / 90.0).ceil().max(1.0) as i32;
    let step = (sweep / parts as f32).to_radians();
    let reach = 4.0 / 3.0 * (step / 4.0).tan();
    let mut angle = start.to_radians();
    let (mut sin, mut cos) = angle.sin_cos();
    if path.is_empty() {
        path.move_to(cx + rx * cos, cy + ry * sin);
    } else {
        path.line_to(cx + rx * cos, cy + ry * sin);
    }
    for _ in 0..parts {
        angle += step;
        let (next_sin, next_cos) = angle.sin_cos();
        path.cubic_to(
            cx + rx * (cos - reach * sin),
            cy + ry * (sin + reach * cos),
            cx + rx * (next_cos + reach * next_sin),
            cy + ry * (next_sin - reach * next_cos),
            cx + rx * next_cos,
            cy + ry * next_sin,
        );
        (sin, cos) = (next_sin, next_cos);
    }
}

/// Straight pieces that follow a path to a tenth of a pixel. Every outline ends where it began.
fn flatten(path: &Path, shift: f32, mut line: impl FnMut(PointF, PointF)) {
    let point = |p: PathPoint| PointF::new(p.x + shift, p.y + shift);
    // How many pieces a curve needs, from how far its control points are off a straight line.
    let pieces = |bend: f32| (bend * 10.0).sqrt().ceil().clamp(1.0, 200.0) as i32;
    let bend = |a: PointF, b: PointF, c: PointF| (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y);
    let (mut start, mut at) = (PointF::default(), PointF::default());
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                line(at, start);
                (start, at) = (point(p), point(p));
            }
            PathSegment::LineTo(p) => {
                line(at, point(p));
                at = point(p);
            }
            PathSegment::QuadTo(p1, p2) => {
                let (a, b, c) = (at, point(p1), point(p2));
                let n = pieces(bend(a, b, c) / 4.0);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let s = 1.0 - t;
                    let mix = |a: f32, b: f32, c: f32| s * s * a + 2.0 * s * t * b + t * t * c;
                    let next = if i == n { c } else { PointF::new(mix(a.x, b.x, c.x), mix(a.y, b.y, c.y)) };
                    line(at, next);
                    at = next;
                }
            }
            PathSegment::CubicTo(p1, p2, p3) => {
                let (a, b, c, d) = (at, point(p1), point(p2), point(p3));
                let n = pieces(bend(a, b, c).max(bend(b, c, d)) * 0.75);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let s = 1.0 - t;
                    let mix = |a: f32, b: f32, c: f32, d: f32| s * s * s * a + 3.0 * s * t * (s * b + t * c) + t * t * t * d;
                    let next = if i == n { d } else { PointF::new(mix(a.x, b.x, c.x, d.x), mix(a.y, b.y, c.y, d.y)) };
                    line(at, next);
                    at = next;
                }
            }
            PathSegment::Close => {
                line(at, start);
                at = start;
            }
        }
    }
    line(at, start);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;
    use crate::pixels::Bitmap;

    fn covered(draw: impl Fn(&mut Canvas)) -> f64 {
        let mut p = Bitmap::new(200, 200);
        draw(&mut Canvas::new(&mut p.surface(), Align::Edges));
        p.iter().map(|c| (c & 255) as f64 / 255.0).sum()
    }

    #[test]
    fn shapes_cover_the_area_they_should() {
        use std::f64::consts::PI;
        const WHITE: u32 = 0xFFFF_FFFF;
        type Draw = fn(&mut Canvas);
        let shapes: [(&str, Draw, f64); 7] = [
            ("disc", |g| g.fill_ellipse(WHITE, 20.0, 20.0, 100.0, 100.0), PI * 2500.0),
            ("ring", |g| g.ellipse(WHITE, 4.0, 20.0, 20.0, 100.0, 100.0), PI * 400.0),
            ("half a ring", |g| g.arc(WHITE, 0.5, 20.0, 20.0, 100.0, 100.0, -90.0, 180.0), PI * 25.0 + PI / 16.0),
            ("frame", |g| g.rectangle(WHITE, 6.0, 20.0, 20.0, 100.0, 60.0), 106.0 * 66.0 - 94.0 * 54.0),
            ("rounded", |g| g.round_rect(Rect::new(10, 10, 110, 60), 10.0, WHITE), 5000.0 - (400.0 - PI * 100.0)),
            ("line", |g| g.lines(WHITE, 10.0, &[PointF::new(20.0, 50.0), PointF::new(120.0, 50.0)]), 1000.0 + PI * 25.0),
            ("dot", |g| g.lines(WHITE, 10.0, &[PointF::new(50.0, 50.0), PointF::new(50.0, 50.0)]), PI * 25.0),
        ];
        for (name, draw, expected) in shapes {
            let area = covered(draw);
            assert!((area - expected).abs() < 2.0 + expected * 0.002, "{name}: {area} instead of {expected}");
        }
    }

    #[test]
    fn a_curve_is_as_dark_at_its_joints_as_between_them() {
        // Long, flat and with many joints: every point on the middle of the line has to be full.
        let points: Vec<PointF> = (0..40).map(|i| PointF::new(20.0 + i as f32 * 4.0, 100.0 + (i % 2) as f32)).collect();
        let mut p = Bitmap::new(200, 200);
        Canvas::new(&mut p.surface(), Align::Middles).lines(0x80FF_FFFF, 12.0, &points);
        for x in 20..176 {
            assert_eq!(p.at(Point::new(x, 100)) & 255, 128, "at {x}");
        }
    }

    #[test]
    fn coordinates_are_edges_for_controls_and_middles_for_the_mouse() {
        for (align, expected) in [(Align::Edges, [128, 128, 0]), (Align::Middles, [0, 255, 0])] {
            let mut p = Bitmap::new(20, 20);
            Canvas::new(&mut p.surface(), align).lines(0xFFFF_FFFF, 1.0, &[PointF::new(5.0, 3.0), PointF::new(5.0, 15.0)]);
            assert_eq!([4, 5, 6].map(|x| p.at(Point::new(x, 9)) & 255), expected);
        }
    }
}
