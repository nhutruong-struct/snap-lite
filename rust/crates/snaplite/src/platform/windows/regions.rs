//! Finds the regions inside an app's window, such as its side bar, toolbar or document, by asking UI Automation. Apps answer at
//! their own pace, so everything happens on a thread of its own and only the latest request counts.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::AppWindow;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement, TreeScope_Children,
    UIA_BoundingRectanglePropertyId,
};

use super::from_win;

const MAX_DEPTH: usize = 64;
const MAX_CHILDREN: i32 = 2000;
const MIN_SIZE: i32 = 8;
const TIMEOUT_MS: u32 = 1000;

/// Browsers and apps built on them list their regions only after someone asks, and need a moment for it. So the first answers
/// are not final: ask again this long after the first time.
const ASK_AGAIN_MS: [u64; 4] = [250, 600, 1200, 2500];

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
    /// `screen` is the captured area; points and regions are relative to its top left corner. `found` receives the window and
    /// its regions at the point, from outside to inside, on another thread.
    pub fn new(screen: Rect, found: impl Fn(isize, Vec<Rect>) + Send + 'static) -> Self {
        let shared = Arc::new(Shared::default());
        let theirs = shared.clone();
        // Nobody waits for it, so that an app that does not answer cannot keep SnapLite from exiting. Without it, whole windows
        // can still be picked.
        let _ = thread::Builder::new().name("Regions".into()).stack_size(512 * 1024).spawn(move || {
            // SAFETY: not the thread type of the main thread: UI Automation asks for one without a message loop. Everything it
            // made is gone before the end.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                    if let Ok(mut search) = Search::new(screen, &theirs) {
                        search.run(found);
                    }
                    CoUninitialize();
                }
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

/// An element of the app. Its children are fetched when the mouse first gets there, and kept.
struct Node {
    element: IUIAutomationElement,
    bounds: Rect,
    children: Option<Vec<Node>>,
}

struct Tree {
    opened: Instant,
    root: Option<Node>,
    times_asked_again: usize,
}

impl Tree {
    fn expires(&self) -> Option<Instant> {
        ASK_AGAIN_MS.get(self.times_asked_again).map(|&ms| self.opened + Duration::from_millis(ms))
    }

    fn is_expired(&self) -> bool {
        self.expires().is_some_and(|at| at <= Instant::now())
    }
}

struct Search<'a> {
    screen: Rect,
    shared: &'a Shared,
    automation: IUIAutomation2,
    request: IUIAutomationCacheRequest,
    everything: IUIAutomationCondition,
    windows: HashMap<isize, Tree>,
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

impl<'a> Search<'a> {
    fn new(screen: Rect, shared: &'a Shared) -> windows::core::Result<Self> {
        // SAFETY: COM is ready on this thread.
        unsafe {
            let automation: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(TIMEOUT_MS)?;
            automation.SetTransactionTimeout(TIMEOUT_MS)?;
            let request = automation.CreateCacheRequest()?;
            request.AddProperty(UIA_BoundingRectanglePropertyId)?;
            let everything = automation.CreateTrueCondition()?;
            Ok(Self { screen, shared, automation, request, everything, windows: HashMap::new() })
        }
    }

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

    /// Layers can cover each other, and some are empty, so all of them are followed to find the smallest region.
    fn explore(&self, node: &mut Node, way: &mut Way, window: AppWindow) {
        if let Some(&last) = way.path.last()
            && way.best.last().is_none_or(|&best| size(last) < size(best))
        {
            way.best.clone_from(&way.path);
        }
        if way.path.len() == MAX_DEPTH || self.is_outdated(window) {
            return;
        }
        if node.children.is_none() {
            node.children = Some(self.children_of(node).unwrap_or_default());
        }
        let p = way.p;
        for child in node.children.iter_mut().flatten().filter(|c| c.bounds.contains(p)) {
            way.path.push(child.bounds);
            self.explore(child, way, window);
            way.path.pop();
        }
    }

    /// The user has moved on to another window or closed the overlay.
    fn is_outdated(&self, window: AppWindow) -> bool {
        let wanted = self.shared.wanted();
        wanted.stop || wanted.next.is_some_and(|next| next.0.handle != window.handle)
    }

    fn open(&self, window: AppWindow) -> Option<Node> {
        let element = unsafe { self.automation.ElementFromHandle(HWND(window.handle as *mut _)) }.ok()?;
        Some(Node { element, bounds: window.bounds, children: None })
    }

    /// Asks the app for all children and their positions in one go.
    fn children_of(&self, parent: &Node) -> windows::core::Result<Vec<Node>> {
        // SAFETY: calls of COM objects that live on this thread.
        unsafe {
            let all = parent.element.FindAllBuildCache(TreeScope_Children, &self.everything, &self.request)?;
            let mut nodes = Vec::new();
            for i in 0..all.Length()?.min(MAX_CHILDREN) {
                let Ok(element) = all.GetElement(i) else { continue };
                let Ok(r) = element.CachedBoundingRectangle() else { continue };
                // Scrolled content can reach far outside the part of the window it is seen through.
                let bounds = from_win(r).offset(-self.screen.l, -self.screen.t).intersect(parent.bounds);
                if bounds.width() >= MIN_SIZE && bounds.height() >= MIN_SIZE {
                    nodes.push(Node { element, bounds, children: None });
                }
            }
            Ok(nodes)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNOACTIVATE, ShowWindow, WINDOW_EX_STYLE,
        WS_CHILD, WS_EX_TOOLWINDOW, WS_VISIBLE,
    };
    use windows::core::w;

    use super::super::create_window;
    use super::*;

    /// The window has to answer meanwhile.
    fn wait_for(answers: &Receiver<(isize, Vec<Rect>)>) -> Option<(isize, Vec<Rect>)> {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            let mut msg = MSG::default();
            // SAFETY: the usual message loop.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            if let Ok(answer) = answers.recv_timeout(Duration::from_millis(5)) {
                return Some(answer);
            }
        }
        None
    }

    #[test]
    fn the_parts_of_a_window_are_found_from_outside_to_inside() {
        // Where nobody sees it.
        let screen = Rect::from_size(-30_000, -30_000, 1000, 800);
        let window = create_window(w!("STATIC"), "parts", WS_EX_TOOLWINDOW, screen).unwrap();
        let part = |parent: HWND, l, t, w, h| unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_CHILD | WS_VISIBLE, l, t, w, h, Some(parent), None, None, None)
                .unwrap()
        };
        let side = part(window, 0, 100, 200, 700);
        part(side, 20, 50, 100, 40);
        part(window, 200, 100, 800, 700);
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };

        let (tell, answers) = channel();
        let finder = RegionFinder::new(screen, move |window, regions| _ = tell.send((window, regions)));
        let app = AppWindow { handle: window.0 as isize, bounds: Rect::from_size(0, 0, 1000, 800) };
        let side = Rect::from_size(0, 100, 200, 700);
        for (p, regions) in [
            (Point::new(30, 160), vec![side, Rect::from_size(20, 150, 100, 40)]),
            (Point::new(150, 600), vec![side]),
            (Point::new(500, 500), vec![Rect::from_size(200, 100, 800, 700)]),
            (Point::new(500, 50), vec![]),
        ] {
            finder.request(app, p);
            assert_eq!(wait_for(&answers), Some((app.handle, regions)), "at {p:?}");
        }
        drop(finder);
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
