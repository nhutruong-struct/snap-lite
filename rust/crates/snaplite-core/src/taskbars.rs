//! Pictures of the whole screen without the taskbar.

use crate::geometry::Rect;
use crate::overlay::Monitor;
use crate::pixels::Bitmap;

/// Removes the taskbars from a picture that shows the given monitors and returns the part that is left. With several monitors
/// a taskbar can lie in the middle of the picture, so it is blanked and not just cut off.
pub fn remove(image: &mut Bitmap, monitors: &[Monitor]) -> Rect {
    let mut kept = Rect::default();
    for m in monitors {
        for taskbar in m.bounds.except(m.work) {
            image.surface().fill(taskbar, 0);
        }
        kept = kept.union(m.work);
    }
    let kept = kept.intersect(image.bounds());
    if kept.is_empty() { image.bounds() } else { kept }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;

    fn white(width: i32, height: i32) -> Bitmap {
        let mut b = Bitmap::new(width, height);
        b.fill(0x00FF_FFFF);
        b
    }

    fn monitor(bounds: Rect, work: Rect) -> Monitor {
        Monitor { bounds, work, scale: 1.0 }
    }

    #[test]
    fn one_monitor_is_cropped_and_between_several_the_taskbar_is_blanked() {
        let mut one = white(400, 300);
        let left = Rect::new(0, 0, 400, 280);
        assert_eq!(remove(&mut one, &[monitor(Rect::new(0, 0, 400, 300), left)]), left);

        // The taskbar of the lower-resolution monitor on the left ends above the bottom of the one on the right.
        let mut two = white(700, 300);
        let monitors = [
            monitor(Rect::new(0, 0, 300, 200), Rect::new(0, 0, 300, 180)),
            monitor(Rect::new(300, 0, 700, 300), Rect::new(300, 0, 700, 280)),
        ];
        assert_eq!(remove(&mut two, &monitors), Rect::new(0, 0, 700, 280));
        assert_eq!(two.at(Point::new(100, 190)), 0);
        assert_eq!(two.at(Point::new(100, 170)), 0x00FF_FFFF);
        assert_eq!(two.at(Point::new(500, 190)), 0x00FF_FFFF);
    }

    #[test]
    fn without_a_work_area_the_whole_picture_stays() {
        let mut image = white(40, 30);
        assert_eq!(remove(&mut image, &[]), Rect::new(0, 0, 40, 30));
    }
}
