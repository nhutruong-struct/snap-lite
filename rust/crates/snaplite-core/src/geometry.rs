//! Points and rectangles in pixels.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

impl PointF {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl From<Point> for PointF {
    fn from(p: Point) -> Self {
        Self::new(p.x as f32, p.y as f32)
    }
}

/// Right and bottom are exclusive. Same layout as a Win32 RECT.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Rect {
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }

    pub const fn from_size(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self::new(x, y, x + w, y + h)
    }

    /// The smallest rectangle containing both pixels.
    pub fn spanning(a: Point, b: Point) -> Self {
        Self::new(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x) + 1, a.y.max(b.y) + 1)
    }

    /// The pixel at a point.
    pub fn at(p: Point) -> Self {
        Self::spanning(p, p)
    }

    pub const fn width(&self) -> i32 {
        self.r - self.l
    }

    pub const fn height(&self) -> i32 {
        self.b - self.t
    }

    pub const fn is_empty(&self) -> bool {
        self.r <= self.l || self.b <= self.t
    }

    pub const fn contains(&self, p: Point) -> bool {
        p.x >= self.l && p.x < self.r && p.y >= self.t && p.y < self.b
    }

    pub const fn contains_rect(&self, r: Rect) -> bool {
        r.l >= self.l && r.r <= self.r && r.t >= self.t && r.b <= self.b
    }

    pub const fn inflate(&self, d: i32) -> Self {
        Self::new(self.l - d, self.t - d, self.r + d, self.b + d)
    }

    pub const fn offset(&self, dx: i32, dy: i32) -> Self {
        Self::new(self.l + dx, self.t + dy, self.r + dx, self.b + dy)
    }

    /// Empty, at the origin, when the two do not touch.
    pub fn intersect(&self, o: Rect) -> Self {
        let r = Self::new(self.l.max(o.l), self.t.max(o.t), self.r.min(o.r), self.b.min(o.b));
        if r.is_empty() { Self::default() } else { r }
    }

    pub fn intersects(&self, o: Rect) -> bool {
        !self.intersect(o).is_empty()
    }

    pub fn union(&self, o: Rect) -> Self {
        if self.is_empty() {
            o
        } else if o.is_empty() {
            *self
        } else {
            Self::new(self.l.min(o.l), self.t.min(o.t), self.r.max(o.r), self.b.max(o.b))
        }
    }

    /// One of a given size in the middle of an area, moved so that all of it is within the bounds.
    pub fn in_middle(area: Rect, bounds: Rect, w: i32, h: i32) -> Self {
        Self::from_size(
            (area.l + (area.width() - w) / 2).clamp(bounds.l, bounds.l.max(bounds.r - w)),
            (area.t + (area.height() - h) / 2).clamp(bounds.t, bounds.t.max(bounds.b - h)),
            w,
            h,
        )
    }

    /// The parts of this rectangle that another does not cover, at most four.
    pub fn except(&self, o: Rect) -> impl Iterator<Item = Rect> + use<> {
        let c = self.intersect(o);
        let parts = if c.is_empty() {
            [*self, Self::default(), Self::default(), Self::default()]
        } else {
            [
                Self::new(self.l, self.t, self.r, c.t),
                Self::new(self.l, c.b, self.r, self.b),
                Self::new(self.l, c.t, c.l, c.b),
                Self::new(c.r, c.t, self.r, c.b),
            ]
        };
        parts.into_iter().filter(|r| !r.is_empty())
    }

    /// The pixel of this rectangle that is nearest to a point.
    pub fn clamp(&self, p: Point) -> Point {
        Point::new(p.x.clamp(self.l, self.r - 1), p.y.clamp(self.t, self.b - 1))
    }
}

/// A length for 96 dpi in the pixels of a monitor, rounded down as everywhere in SnapLite.
pub fn scaled(length: f32, scale: f32) -> i32 {
    (length * scale) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_another_rectangle_does_not_cover_adds_up_to_the_rest() {
        let all = Rect::new(0, 0, 100, 80);
        for hole in [Rect::new(10, 10, 20, 20), Rect::new(-5, -5, 50, 50), Rect::new(30, -5, 60, 200), Rect::new(200, 200, 300, 300), all] {
            let parts: Vec<Rect> = all.except(hole).collect();
            let area: i32 = parts.iter().map(|r| r.width() * r.height()).sum();
            let covered = all.intersect(hole);
            assert_eq!(area, 100 * 80 - covered.width() * covered.height(), "{hole:?}");
            for (i, a) in parts.iter().enumerate() {
                assert!(all.contains_rect(*a) && !a.intersects(hole));
                assert!(parts[..i].iter().all(|b| !a.intersects(*b)));
            }
        }
        assert_eq!(Rect::default().except(all).count(), 0);
    }

    #[test]
    fn a_dialog_stays_within_its_bounds_even_at_a_corner() {
        let bounds = Rect::new(0, 0, 1000, 700);
        assert_eq!(Rect::in_middle(Rect::new(0, 0, 40, 40), bounds, 300, 200), Rect::from_size(0, 0, 300, 200));
        assert_eq!(Rect::in_middle(Rect::new(400, 300, 600, 500), bounds, 300, 200), Rect::from_size(350, 300, 300, 200));
        assert_eq!(Rect::in_middle(bounds, bounds, 2000, 900).l, 0);
    }
}
