//! The way of the mouse pointer over the last moments. New places come in irregularly, over Remote Desktop only some
//! thirty times a second, which looks jerky when each frame of the video takes the newest one. So the pointer is shown
//! as it was [`DELAY`] ago: by then the next place is known, and it can move there evenly. The delay is little more than
//! the age of the picture under it, which has been through the compositor and the capture.
//! The moments are when a place was heard of, not when the hand was there, and the two differ by a few milliseconds
//! each time. Straight lines between the places therefore change their speed at every one of them; the mean over
//! [`SMOOTHING`] does not.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::clock::SECOND;
use crate::geometry::{Point, PointF};

/// How long the next place may take to be heard of. Few take longer, and the mean covers for those.
const LEAD: i64 = SECOND / 30;
const SMOOTHING: i64 = SECOND / 10;
const SAMPLES: i64 = 16;
pub const DELAY: i64 = LEAD + SMOOTHING / 2;
/// More than two seconds of a mouse that never rests: frames may be made up for that late
/// ([`FrameClock`](super::plan::FrameClock)).
const REMEMBERED: usize = 1024;

#[derive(Clone, Copy)]
struct Place<C> {
    moment: i64,
    at: Point,
    /// What it looks like, or `None` when it is hidden.
    cursor: Option<C>,
}

struct Places<C> {
    ring: Vec<Place<C>>,
    count: usize,
}

impl<C: Copy> Places<C> {
    fn last(&self, back: usize) -> Place<C> {
        self.ring[(self.count - 1 - back) % REMEMBERED]
    }

    /// How many places are newer than the one it was at; the oldest one stands for all before it.
    fn before(&self, moment: i64) -> usize {
        let mut back = 0;
        while back + 1 < self.ring.len() && self.last(back).moment > moment {
            back += 1;
        }
        back
    }

    /// On the straight line from one place to the next.
    fn between(&self, moment: i64) -> PointF {
        let back = self.before(moment);
        let from = self.last(back);
        if back == 0 {
            return from.at.into();
        }
        // After a rest it did not take all that time to the next place: it left shortly before it.
        let to = self.last(back - 1);
        let left = from.moment.max(to.moment - LEAD);
        let way = ((moment - left) as f32 / (to.moment - left).max(1) as f32).clamp(0.0, 1.0);
        PointF::new(from.at.x as f32 + (to.at.x - from.at.x) as f32 * way, from.at.y as f32 + (to.at.y - from.at.y) as f32 * way)
    }
}

/// Written by the thread that follows the mouse and read by the one that records. `C` is how the system names a look of
/// the pointer.
pub struct PointerPath<C> {
    places: Mutex<Places<C>>,
}

impl<C: Copy + PartialEq> Default for PointerPath<C> {
    fn default() -> Self {
        Self { places: Mutex::new(Places { ring: Vec::with_capacity(REMEMBERED), count: 0 }) }
    }
}

impl<C: Copy + PartialEq> PointerPath<C> {
    fn places(&self) -> MutexGuard<'_, Places<C>> {
        self.places.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `moment` is on the clock of the recording and never earlier than the last one; `cursor` is `None` when the pointer
    /// is hidden.
    pub fn add(&self, moment: i64, at: Point, cursor: Option<C>) {
        let mut places = self.places();
        if places.count > 0 {
            let last = places.last(0);
            if last.at == at && last.cursor == cursor {
                return;
            }
        }
        let place = Place { moment, at, cursor };
        let index = places.count % REMEMBERED;
        if index < places.ring.len() {
            places.ring[index] = place;
        } else {
            places.ring.push(place);
        }
        places.count += 1;
    }

    /// The pointer to show in the picture of a moment, or `None` when it was hidden.
    pub fn at(&self, moment: i64) -> Option<(PointF, C)> {
        let moment = moment - DELAY;
        let places = self.places();
        if places.count == 0 {
            return None;
        }
        let cursor = places.last(places.before(moment)).cursor?;
        let (mut x, mut y) = (0.0, 0.0);
        for i in 0..SAMPLES {
            let p = places.between(moment - SMOOTHING / 2 + SMOOTHING * i / (SAMPLES - 1));
            x += p.x;
            y += p.y;
        }
        Some((PointF::new(x / SAMPLES as f32, y / SAMPLES as f32), cursor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 10_000;
    const GAPS: [i64; 9] = [16, 31, 17, 45, 32, 30, 48, 15, 33];

    fn walk(mut heard: impl FnMut(usize, i64)) {
        let mut t = 1000;
        for i in 0.. {
            if t >= 3000 {
                break;
            }
            heard(i, t);
            t += GAPS[i % GAPS.len()];
        }
    }

    #[test]
    fn irregular_places_become_even_steps_at_60_frames_a_second() {
        // To the right at 2 pixels a millisecond, heard of as over Remote Desktop on a busy computer.
        let path = PointerPath::default();
        let mut newest = Vec::new();
        walk(|_, t| {
            path.add(t * MS, Point::new(t as i32 * 2, 500), Some(7));
            newest.push((t, t as i32 * 2));
        });
        let (mut steps, mut jerky) = (Vec::new(), Vec::new());
        let (mut x, mut seen) = (0.0, 0);
        for frame in 0..100 {
            let now = 1150 * MS + frame * SECOND / 60;
            let (p, cursor) = path.at(now).unwrap();
            assert_eq!((p.y, cursor), (500.0, 7));
            let last = newest.iter().rev().find(|n| n.0 * MS <= now).unwrap().1;
            if frame > 0 {
                steps.push(p.x - x);
                jerky.push(last - seen);
            }
            (x, seen) = (p.x, last);
        }
        assert!(jerky.contains(&0)); // the newest place alone stands still in some frames
        assert!(steps.iter().all(|s| (33.3 * 0.85..=33.3 * 1.15).contains(s)), "{steps:?}");
    }

    /// A place is heard of some milliseconds after the hand was there, never the same number of them. In a recording
    /// over Remote Desktop, the steps of the pointer were 32 % off those around them.
    #[test]
    fn places_that_come_early_or_late_do_not_make_it_jerk() {
        let late = [0, 9, 3, 14, 1, 11, 6, 0, 13, 4, 8];
        let path = PointerPath::default();
        walk(|i, t| path.add((t + late[i % late.len()]) * MS, Point::new(t as i32 * 2, 500), Some(7)));
        let steps: Vec<f32> = (0..100)
            .map(|frame| {
                let now = 1150 * MS + frame * SECOND / 60;
                path.at(now + SECOND / 60).unwrap().0.x - path.at(now).unwrap().0.x
            })
            .collect();
        assert!(steps.iter().all(|s| (33.3 * 0.75..=33.3 * 1.3).contains(s)), "{steps:?}"); // 15 to 53 without the mean
        let off = steps.iter().map(|s| (s - 33.3).abs()).sum::<f32>() / steps.len() as f32 / 33.3;
        assert!((0.0..=0.08).contains(&off), "{off}"); // 0.2 without it
    }

    #[test]
    fn after_a_rest_it_leaves_shortly_before_it_arrives_and_then_stays() {
        let path = PointerPath::default();
        assert!(path.at(0).is_none());
        path.add(0, Point::new(10, 10), Some(7));
        path.add(1000 * MS, Point::new(110, 10), Some(7));
        let at = |ms: i64| path.at(ms * MS + DELAY).unwrap().0.x;
        let delay = DELAY / MS;
        assert_eq!(at(500), 10.0);
        assert_eq!(at(1000 - delay - 1), 10.0);
        assert!((at(983) - 60.0).abs() <= 2.0); // half of the 33 ms that the next place may take to be heard of
        assert_eq!(at(1050), 110.0);
        assert_eq!(at(9000), 110.0);
        // It starts and stops gently instead of all at once.
        let (first, middle) = (at(1000 - delay + 20) - at(1000 - delay), at(993) - at(973));
        assert!((1.0..=middle / 2.0).contains(&first), "{first} {middle}");
    }

    #[test]
    fn it_is_gone_while_hidden_and_changes_its_look_where_it_did() {
        let path = PointerPath::default();
        path.add(100 * MS, Point::new(10, 10), Some(7));
        path.add(200 * MS, Point::new(10, 10), None);
        path.add(300 * MS, Point::new(50, 50), Some(8));
        let look = |ms: i64| path.at(ms * MS + DELAY).map(|p| p.1);
        assert_eq!(look(150), Some(7));
        assert_eq!(look(250), None);
        assert_eq!(look(300), Some(8));
    }

    #[test]
    fn places_older_than_it_remembers_do_no_harm() {
        let path = PointerPath::default();
        for i in 0..5000 {
            path.add(i * 4 * MS, Point::new(i as i32, 0), Some(7));
        }
        assert_eq!(path.at(5020 * 4 * MS + DELAY).unwrap().0.x, 4999.0);
        assert!((path.at(0).unwrap().0.x - (5000 - 1024) as f32).abs() <= 1.0);
    }
}
