//! The overlay shown while capturing: choosing an area, drawing on it, and its toolbars.

pub mod brush;
pub mod buttons;
pub mod controller;
pub mod crosshair;
pub mod flyout;
pub mod history;
pub mod magnifier;
pub mod painter;
pub mod palette;
pub mod record_bar;
pub mod selection;
pub mod shapes;
pub mod start_bar;
pub mod text_editor;
pub mod toolbar;

use crate::geometry::{Point, Rect};
use buttons::ButtonId;

/// Colour, width and the tools of the toolbar, kept between captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawingStyle {
    pub color: u32,
    pub marker_color: u32,
    pub width: i32,
    /// Of each kind in [`toolbar::KINDS`] the tool that was used last: the one that its button shows.
    pub tools: [ButtonId; 3],
}

impl Default for DrawingStyle {
    fn default() -> Self {
        Self { color: 0xFFFF_3B30, marker_color: 0xFFFF_D60A, width: 3, tools: [ButtonId::Pen, ButtonId::Arrow, ButtonId::Tick] }
    }
}

/// A window of an app that can be captured with a click.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AppWindow {
    /// What the system calls it by.
    pub handle: isize,
    /// Its visible area, relative to the top left corner of the captured screen area.
    pub bounds: Rect,
}

/// In the coordinates of the image.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Monitor {
    pub bounds: Rect,
    /// The part without the taskbar.
    pub work: Rect,
    /// 1.5 for 150 %.
    pub scale: f32,
}

impl Monitor {
    /// What a picture of it shows, with or without its taskbar.
    pub fn part(&self, with_taskbar: bool) -> Rect {
        let work = self.work.intersect(self.bounds);
        if with_taskbar || work.is_empty() { self.bounds } else { work }
    }
}

/// The monitor that shows most of an area, or the nearest one.
pub fn monitor_at(monitors: &[Monitor], area: Rect) -> Monitor {
    let shown = |m: &Monitor| {
        let part = m.bounds.intersect(area);
        part.width() as i64 * part.height() as i64
    };
    let away = |m: &Monitor| {
        let middle = Point::new((area.l + area.r) / 2, (area.t + area.b) / 2);
        let nearest = m.bounds.clamp(middle);
        ((nearest.x - middle.x) as i64).pow(2) + ((nearest.y - middle.y) as i64).pow(2)
    };
    *monitors.iter().max_by_key(|m| (shown(m), -away(m))).expect("there is always a monitor")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_without_its_taskbar_is_its_work_area_if_it_has_one() {
        let (bounds, work) = (Rect::new(1000, 200, 3000, 1400), Rect::new(1000, 200, 3000, 1350));
        let monitor = Monitor { bounds, work, scale: 1.0 };
        assert_eq!((monitor.part(true), monitor.part(false)), (bounds, work));
        assert_eq!(Monitor { work: Rect::default(), ..monitor }.part(false), bounds);
    }

    #[test]
    fn an_area_belongs_to_the_monitor_that_shows_most_of_it() {
        let of = |bounds| Monitor { bounds, work: bounds, scale: 1.0 };
        let (left, right) = (of(Rect::new(0, 0, 1000, 800)), of(Rect::new(1000, 200, 3000, 1400)));
        let both = [left, right];
        for (area, expected) in [
            (Rect::new(900, 300, 1050, 400), left),
            (Rect::new(900, 300, 1200, 400), right),
            (Rect::new(0, 0, 3000, 1400), right),
            (Rect::at(Point::new(999, 0)), left),
            (Rect::new(400, 900, 410, 910), left), // in the gap below it
            (Rect::new(5000, 0, 5010, 10), right),
        ] {
            assert_eq!(monitor_at(&both, area), expected, "{area:?}");
        }
    }
}
