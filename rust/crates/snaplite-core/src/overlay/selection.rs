//! The selected rectangle and how mouse drags and arrow keys change it.

use crate::geometry::{Point, Rect};

const MIN_SIZE: i32 = 3;
/// A new selection starts a little later than the smallest one allowed, because a click often wobbles by a few pixels.
const START_SIZE: i32 = 6;

/// Which edge of the selection a point is on, along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    None,
    /// Left or top.
    Low,
    /// Right or bottom.
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitZone {
    Outside,
    Inside,
    Border { x: Edge, y: Edge },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    New,
    Move,
    Resize { x: Edge, y: Edge },
}

pub struct Selection {
    bounds: Rect,
    rect: Rect,
    drag: Option<Drag>,
    /// The selection and the mouse when the drag began.
    start: Rect,
    anchor: Point,
}

impl Selection {
    /// It always stays within the bounds.
    pub fn new(bounds: Rect) -> Self {
        Self { bounds, rect: Rect::default(), drag: None, start: Rect::default(), anchor: Point::default() }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn exists(&self) -> bool {
        !self.rect.is_empty()
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether the drag sets where an edge goes, rather than moving the whole rectangle.
    pub fn is_shaping(&self) -> bool {
        matches!(self.drag, Some(Drag::New | Drag::Resize { .. }))
    }

    /// `outer` and `inner` say how far outside and inside the border still counts as the border.
    pub fn hit_test(&self, p: Point, outer: i32, inner: i32) -> HitZone {
        let r = self.rect;
        if !self.exists() || !r.inflate(outer).contains(p) {
            return HitZone::Outside;
        }
        // On a tiny selection the borders must leave room to grab the middle.
        let edge = |at: i32, low: i32, high: i32| {
            let inner = inner.min((high - low) / 4);
            if at < low + inner {
                Edge::Low
            } else if at >= high - inner {
                Edge::High
            } else {
                Edge::None
            }
        };
        match (edge(p.x, r.l, r.r), edge(p.y, r.t, r.b)) {
            (Edge::None, Edge::None) => HitZone::Inside,
            (x, y) => HitZone::Border { x, y },
        }
    }

    pub fn begin_new(&mut self, p: Point) {
        self.begin(Drag::New, p);
    }

    pub fn begin_move(&mut self, p: Point) {
        self.begin(Drag::Move, p);
    }

    pub fn begin_resize(&mut self, p: Point, x: Edge, y: Edge) {
        self.begin(Drag::Resize { x, y }, p);
    }

    fn begin(&mut self, drag: Drag, p: Point) {
        self.drag = Some(drag);
        self.start = self.rect;
        self.anchor = self.bounds.clamp(p);
    }

    pub fn drag_to(&mut self, p: Point) {
        let p = self.bounds.clamp(p);
        let (dx, dy) = (p.x - self.anchor.x, p.y - self.anchor.y);
        match self.drag {
            None => {}
            Some(Drag::New) => {
                let r = Rect::spanning(self.anchor, p);
                // Keep the old selection until the drag is clearly not just a click.
                if self.rect != self.start || (r.width() >= START_SIZE && r.height() >= START_SIZE) {
                    self.rect = r;
                }
            }
            Some(Drag::Move) => self.rect = self.moved(self.start, dx, dy),
            Some(Drag::Resize { x, y }) => {
                // Dragging past the opposite edge flips the rectangle.
                let pull = |edge: Edge, low: i32, high: i32, by: i32| {
                    let (a, b) = match edge {
                        Edge::None => (low, high),
                        Edge::Low => (low + by, high),
                        Edge::High => (low, high + by),
                    };
                    (a.min(b), a.max(b))
                };
                let (l, r) = pull(x, self.start.l, self.start.r, dx);
                let (t, b) = pull(y, self.start.t, self.start.b, dy);
                self.rect = Rect::new(l, t, r, b).intersect(self.bounds);
            }
        }
    }

    pub fn end_drag(&mut self) {
        if self.drag.take().is_some() && (self.rect.width() < MIN_SIZE || self.rect.height() < MIN_SIZE) {
            self.rect = self.start;
        }
    }

    pub fn clear(&mut self) {
        self.rect = Rect::default();
    }

    pub fn set(&mut self, r: Rect) {
        self.rect = r.intersect(self.bounds);
    }

    pub fn nudge(&mut self, dx: i32, dy: i32) {
        self.rect = self.moved(self.rect, dx, dy);
    }

    pub fn grow(&mut self, dx: i32, dy: i32) {
        let r = &mut self.rect;
        r.r = (r.r + dx).min(self.bounds.r).max((r.l + MIN_SIZE).min(self.bounds.r));
        r.b = (r.b + dy).min(self.bounds.b).max((r.t + MIN_SIZE).min(self.bounds.b));
    }

    fn moved(&self, r: Rect, dx: i32, dy: i32) -> Rect {
        let b = self.bounds;
        r.offset(dx.clamp(b.l - r.l, b.r - r.r), dy.clamp(b.t - r.t, b.b - r.b))
    }
}
