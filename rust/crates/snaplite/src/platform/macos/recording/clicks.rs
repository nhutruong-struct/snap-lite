//! Notices clicks in the recorded area. macOS tells about those in the windows of other apps, so clicks on the bar, which is not in the
//! video, are neither seen nor heard in it.

use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask};
use objc2_core_graphics::CGEvent;
use snaplite_core::geometry::Rect;
use snaplite_core::recording::click_rings::ClickRings;
use snaplite_core::recording::pointer_path;

use super::super::now;
use super::super::screen::Displays;

/// What was clicked so far, for the thread that records.
#[derive(Clone, Default)]
pub struct Clicks {
    pub count: Arc<AtomicU32>,
    pub rings: Arc<ClickRings>,
}

pub struct ClickWatch {
    pub clicks: Clicks,
    monitor: Option<Retained<AnyObject>>,
}

impl ClickWatch {
    /// `area` is on the screen; clicks elsewhere are not in the picture.
    pub fn new(area: Rect, displays: Displays) -> Self {
        let clicks = Clicks::default();
        let its = clicks.clone();
        let hear = RcBlock::new(move |event: NonNull<NSEvent>| {
            // SAFETY: the event lives as long as this call.
            let at = unsafe { event.as_ref() }.CGEvent().map(|e| CGEvent::location(Some(&e)));
            if let Some(at) = at.map(|at| displays.pixel_at(at)).filter(|&at| area.contains(at)) {
                // The pointer is in the picture where it is, so its rings must not be late.
                its.rings.add(now() - pointer_path::DELAY, at);
                its.count.fetch_add(1, Ordering::AcqRel);
            }
        });
        let which = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        Self { clicks, monitor: NSEvent::addGlobalMonitorForEventsMatchingMask_handler(which, &hear) }
    }
}

impl Drop for ClickWatch {
    fn drop(&mut self) {
        if let Some(monitor) = &self.monitor {
            // SAFETY: it is what macOS gave for this.
            unsafe { NSEvent::removeMonitor(monitor) };
        }
    }
}
