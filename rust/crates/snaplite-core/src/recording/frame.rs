//! Where the pointer and the marks of its clicks go in a frame of the video: every frame has them in their own places,
//! however rarely the screen itself is refreshed.

use super::clock::SECOND;
use super::plan::VideoPlan;
use crate::geometry::{Point, PointF, Rect};

/// All animated pointers that come with Windows change this often.
pub const STEP_TIME: i64 = SECOND / 20;
pub const MAX_STEPS: usize = 64;

/// Pixels of the video for each pixel of the screen, across and down.
pub fn video_scale(plan: VideoPlan) -> (f32, f32) {
    (plan.width as f32 / plan.source.width() as f32, plan.height as f32 / plan.source.height() as f32)
}

/// The size in the video of a picture of the pointer that is `width` × `height` on the screen.
pub fn pointer_size(plan: VideoPlan, width: i32, height: i32) -> (i32, i32) {
    let (x, y) = video_scale(plan);
    (((width as f32 * x).round_ties_even() as i32).max(1), ((height as f32 * y).round_ties_even() as i32).max(1))
}

/// Where the pointer is drawn: `at` is its place on the screen, `hotspot` the point of its picture that is there, and
/// `size` what [`pointer_size`] said.
pub fn pointer_rect(plan: VideoPlan, at: PointF, hotspot: Point, size: (i32, i32)) -> Rect {
    let (x, y) = video_scale(plan);
    Rect::from_size(
        ((at.x - hotspot.x as f32 - plan.source.l as f32) * x).round_ties_even() as i32,
        ((at.y - hotspot.y as f32 - plan.source.t as f32) * y).round_ties_even() as i32,
        size.0,
        size.1,
    )
}

/// Where a picture of the pointer that has the scale of the video already goes: `at` is its place on the screen, `hotspot` the
/// point of the picture that is there, in pixels of the video. Between pixels of the screen it moves by those of the video.
pub fn shape_rect(plan: VideoPlan, at: PointF, hotspot: Point, size: (i32, i32)) -> Rect {
    let (x, y) = video_scale(plan);
    Rect::from_size(
        ((at.x - plan.source.l as f32) * x).round_ties_even() as i32 - hotspot.x,
        ((at.y - plan.source.t as f32) * y).round_ties_even() as i32 - hotspot.y,
        size.0,
        size.1,
    )
}

/// Where a ring of `size` pixels goes around the pixel that was clicked: about its middle.
pub fn ring_rect(plan: VideoPlan, at: Point, size: i32) -> Rect {
    let (scale_x, scale_y) = video_scale(plan);
    let x = (at.x as f32 + 0.5 - plan.source.l as f32) * scale_x;
    let y = (at.y as f32 + 0.5 - plan.source.t as f32) * scale_y;
    let corner = |v: f32| (v - size as f32 / 2.0).round_ties_even() as i32;
    Rect::from_size(corner(x), corner(y), size, size)
}

/// Which picture of an animated pointer with `steps` of them shows at a moment.
pub fn animation_step(moment: i64, steps: usize) -> usize {
    (moment / STEP_TIME) as usize % steps.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_drawn_over_the_picture_is_enlarged_with_it() {
        let plan = VideoPlan { source: Rect::new(1000, 500, 1640, 860), width: 1920, height: 1080 };
        assert_eq!(pointer_size(plan, 32, 32), (96, 96));
        let at = PointF::new(1300.0, 700.0);
        assert_eq!(pointer_rect(plan, at, Point::new(2, 1), (96, 96)), Rect::from_size(894, 597, 96, 96));
        assert_eq!(ring_rect(plan, Point::new(1300, 700), 101), Rect::from_size(851, 551, 101, 101));
        // Drawn at the size of the video already: its point is where the mouse is, also between two pixels of the screen.
        assert_eq!(shape_rect(plan, at, Point::new(6, 3), (84, 120)), Rect::from_size(894, 597, 84, 120));
        assert_eq!(shape_rect(plan, PointF::new(1300.5, 699.34), Point::new(6, 3), (84, 120)), Rect::from_size(896, 595, 84, 120));
        assert_eq!(animation_step(18 * STEP_TIME, 18), 0);
        assert_eq!(animation_step(5 * STEP_TIME + 1, 18), 5);
    }
}
