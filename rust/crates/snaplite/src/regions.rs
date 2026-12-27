//! Finds the regions inside an app's window, such as its side bar, toolbar or document, from what the system tells about the parts
//! of a window. Apps answer at their own pace, so everything happens on a thread of its own and only the latest request counts.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::AppWindow;

const MAX_DEPTH: usize = 64;
/// Of a single part. What has more is a long list, whose entries nobody picks one by one.
pub const MAX_CHILDREN: usize = 2000;
const MIN_SIZE: i32 = 8;
/// How long an app has to answer.
pub const PATIENCE: Duration = Duration::from_secs(1);

/// Some apps, such as browsers, list their regions only after someone asks, and need a moment for it. So the first answers are not
/// final: ask again this long after the first time.
const ASK_AGAIN_MS: [u64; 4] = [250, 600, 1200, 2500];

/// How a system tells about the parts of windows. It lives on the thread of the search.
pub trait Parts {
    type Part;

    /// What stands for a whole window.
    fn of_window(&mut self, window: AppWindow) -> Option<Self::Part>;

    /// The parts right inside another one that can be seen, and where they are, relative to the captured area.
    fn inside(&mut self, part: &Self::Part) -> Vec<(Self::Part, Rect)>;
}

#[derive(Default)]
struct Wanted {
    next: Option<(AppWindow, Point)>,
    stop: bool,
}

#[derive(Default)]
struct Shared {
    wanted: Mutex<Wanted>,
    changed: Condvar,
}

impl Shared {
    fn wanted(&self) -> MutexGuard<'_, Wanted> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Dropping it ends the search.
pub struct RegionFinder(Arc<Shared>);

impl RegionFinder {
    /// `open` is called on the thread of the search. `found` receives a window and its regions at the point that was asked for, from
    /// outside to inside, on that thread too.
    pub fn new<P: Parts>(open: impl FnOnce() -> Option<P> + Send + 'static, found: impl Fn(isize, Vec<Rect>) + Send + 'static) -> Self {
        let shared = Arc::new(Shared::default());
        let theirs = shared.clone();
        // Nobody waits for it, so that an app that does not answer cannot keep SnapLite from exiting. Without it, whole windows
        // can still be picked.
        let _ = thread::Builder::new().name("Regions".into()).stack_size(512 * 1024).spawn(move || {
            if let Some(parts) = open() {
                Search { windows: HashMap::new(), parts, shared: &theirs }.run(found);
            }
        });
        Self(shared)
    }

    pub fn request(&self, window: AppWindow, p: Point) {
        self.0.wanted().next = Some((window, p));
        self.0.changed.notify_one();
    }
}

impl Drop for RegionFinder {
    fn drop(&mut self) {
        self.0.wanted().stop = true;
        self.0.changed.notify_one();
    }
}

/// A part of the app. What is inside is fetched when the mouse first gets there, and kept.
struct Node<P> {
    part: P,
    bounds: Rect,
    children: Option<Vec<Node<P>>>,
}

struct Tree<P> {
    opened: Instant,
    root: Option<Node<P>>,
    times_asked_again: usize,
}

impl<P> Tree<P> {
    fn expires(&self) -> Option<Instant> {
        ASK_AGAIN_MS.get(self.times_asked_again).map(|&ms| self.opened + Duration::from_millis(ms))
    }

    fn is_expired(&self) -> bool {
        self.expires().is_some_and(|at| at <= Instant::now())
    }
}

struct Search<'a, P: Parts> {
    /// Goes before what it came from.
    windows: HashMap<isize, Tree<P::Part>>,
    parts: P,
    shared: &'a Shared,
}

/// The way to the smallest region at a point.
struct Way {
    p: Point,
    path: Vec<Rect>,
    best: Vec<Rect>,
}

fn size(r: Rect) -> i64 {
    r.width() as i64 * r.height() as i64
}

impl<P: Parts> Search<'_, P> {
    fn run(&mut self, found: impl Fn(isize, Vec<Rect>)) {
        let mut current: Option<(AppWindow, Point)> = None;
        let mut known = Vec::new();
        while let Some((now, asked)) = self.next(current) {
            current = Some(now);
            let regions = self.regions_at(now.0, now.1);
            if asked || regions != known {
                found(now.0.handle, regions.clone());
            }
            known = regions;
        }
    }

    /// Waits until there is something to look for: a new request, or the last one again because the app may know more by now.
    /// `None` when the search is over.
    fn next(&self, current: Option<(AppWindow, Point)>) -> Option<((AppWindow, Point), bool)> {
        let again = current.and_then(|c| self.windows.get(&c.0.handle)?.expires());
        let mut wanted = self.shared.wanted();
        loop {
            if wanted.stop {
                return None;
            }
            if let Some(next) = wanted.next.take() {
                return Some((next, true));
            }
            let wait = again.map(|at| at.saturating_duration_since(Instant::now()));
            wanted = match (current, wait) {
                (Some(current), Some(Duration::ZERO)) => return Some((current, false)),
                (_, Some(wait)) => self.shared.changed.wait_timeout(wanted, wait).unwrap_or_else(PoisonError::into_inner).0,
                (_, None) => self.shared.changed.wait(wanted).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    fn regions_at(&mut self, window: AppWindow, p: Point) -> Vec<Rect> {
        let mut tree = self.windows.remove(&window.handle).unwrap_or_else(|| Tree {
            opened: Instant::now(),
            root: self.open(window),
            times_asked_again: 0,
        });
        if tree.is_expired() {
            while tree.is_expired() {
                tree.times_asked_again += 1;
            }
            tree.root = self.open(window);
        }
        let mut way = Way { p, path: Vec::new(), best: Vec::new() };
        if let Some(root) = &mut tree.root {
            self.explore(root, &mut way, window);
        }
        self.windows.insert(window.handle, tree);
        way.best
    }

    fn open(&mut self, window: AppWindow) -> Option<Node<P::Part>> {
        Some(Node { part: self.parts.of_window(window)?, bounds: window.bounds, children: None })
    }

    /// Layers can cover each other, and some are empty, so all of them are followed to find the smallest region.
    fn explore(&mut self, node: &mut Node<P::Part>, way: &mut Way, window: AppWindow) {
        if let Some(&last) = way.path.last()
            && way.best.last().is_none_or(|&best| size(last) < size(best))
        {
            way.best.clone_from(&way.path);
        }
        if way.path.len() == MAX_DEPTH || self.is_outdated(window) {
            return;
        }
        let p = way.p;
        for child in self.children_of(node).iter_mut().filter(|c| c.bounds.contains(p)) {
            way.path.push(child.bounds);
            self.explore(child, way, window);
            way.path.pop();
        }
    }

    fn children_of<'n>(&mut self, node: &'n mut Node<P::Part>) -> &'n mut [Node<P::Part>] {
        node.children.get_or_insert_with(|| {
            let parts = self.parts.inside(&node.part).into_iter();
            // Scrolled content can reach far outside the part of the window it is seen through.
            let nodes = parts.map(|(part, at)| Node { part, bounds: at.intersect(node.bounds), children: None });
            nodes.filter(|n| n.bounds.width() >= MIN_SIZE && n.bounds.height() >= MIN_SIZE).collect()
        })
    }

    /// The user has moved on to another window or closed the overlay.
    fn is_outdated(&self, window: AppWindow) -> bool {
        let wanted = self.shared.wanted();
        wanted.stop || wanted.next.is_some_and(|next| next.0.handle != window.handle)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    const WINDOW: AppWindow = AppWindow { handle: 7, bounds: Rect::new(0, 0, 1000, 800) };
    const LONG: Duration = Duration::from_secs(10);

    /// A window with a layer over everything, a side bar with a button, and a document that is longer than what is seen of it. The
    /// button is only told about from the second time on.
    #[derive(Default)]
    struct App {
        times: usize,
    }

    impl Parts for App {
        type Part = &'static str;

        fn of_window(&mut self, window: AppWindow) -> Option<&'static str> {
            self.times += 1;
            (window == WINDOW).then_some("window")
        }

        fn inside(&mut self, part: &&'static str) -> Vec<(&'static str, Rect)> {
            match *part {
                "window" => vec![
                    ("layer", WINDOW.bounds),
                    ("side bar", Rect::new(0, 100, 200, 800)),
                    ("document", Rect::new(200, 100, 1000, 9000)),
                    ("line", Rect::new(200, 100, 1000, 104)),
                ],
                "side bar" if self.times > 1 => vec![("button", Rect::new(20, 150, 120, 190))],
                "document" => vec![("paragraph", Rect::new(220, 700, 980, 1200))],
                _ => vec![],
            }
        }
    }

    fn search() -> (RegionFinder, Receiver<(isize, Vec<Rect>)>) {
        let (tell, answers) = channel();
        (RegionFinder::new(|| Some(App::default()), move |window, regions| _ = tell.send((window, regions))), answers)
    }

    #[test]
    fn the_smallest_region_is_found_and_everything_around_it() {
        let (finder, answers) = search();
        let document = Rect::new(200, 100, 1000, 800);
        for (p, regions) in [
            (Point::new(500, 500), vec![document]),
            (Point::new(500, 750), vec![document, Rect::new(220, 700, 980, 800)]),
            (Point::new(500, 102), vec![document]),
            (Point::new(500, 50), vec![WINDOW.bounds]),
        ] {
            finder.request(WINDOW, p);
            assert_eq!(answers.recv_timeout(LONG), Ok((7, regions)), "at {p:?}");
        }
        finder.request(AppWindow { handle: 8, ..WINDOW }, Point::new(500, 500));
        assert_eq!(answers.recv_timeout(LONG), Ok((8, vec![])));
    }

    #[test]
    fn an_app_that_knows_more_a_moment_later_is_asked_again() {
        let (finder, answers) = search();
        let side = Rect::new(0, 100, 200, 800);
        finder.request(WINDOW, Point::new(30, 160));
        assert_eq!(answers.recv_timeout(LONG), Ok((7, vec![side])));
        assert_eq!(answers.recv_timeout(LONG), Ok((7, vec![side, Rect::new(20, 150, 120, 190)])));
        drop(finder);
        assert!(answers.recv_timeout(LONG).is_err(), "the search is over");
    }
}
