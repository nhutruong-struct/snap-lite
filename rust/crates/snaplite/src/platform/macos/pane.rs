//! A small window without a frame that SnapLite paints: pins, and what is shown while recording.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2_app_kit::{NSFloatingWindowLevel, NSWindowCollectionBehavior};
use objc2_core_foundation::CGRect;

use super::event_loop;
use super::view::{Owner, Panel, View};

/// How a pane looks and where it belongs.
#[derive(Clone, Copy, Default)]
pub struct Look {
    /// Of its corners, in points.
    pub radius: f64,
    /// Lets the mouse through to what is below.
    pub ignores_mouse: bool,
    /// Whether it is above everything, also the menu bar.
    pub is_on_top: bool,
}

pub struct Pane {
    pub panel: Retained<Panel>,
    pub view: Retained<View>,
}

thread_local!(static GONE: RefCell<Vec<(Retained<Panel>, Retained<View>)>> = const { RefCell::new(Vec::new()) });

impl Pane {
    /// `frame` is as AppKit counts. Not shown yet.
    pub fn new(owner: Box<dyn Owner>, frame: CGRect, look: Look) -> Self {
        let inside = CGRect::new(Default::default(), frame.size);
        let view = View::rounded(owner, inside, look.radius);
        let panel = Panel::new(frame, &view);
        panel.setLevel(if look.is_on_top { objc2_app_kit::NSScreenSaverWindowLevel - 1 } else { NSFloatingWindowLevel });
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setIgnoresMouseEvents(look.ignores_mouse);
        panel.setHasShadow(!look.ignores_mouse);
        Self { panel, view }
    }

    pub fn show(&self) {
        self.panel.orderFrontRegardless();
    }

    pub fn frame(&self) -> CGRect {
        self.panel.frame()
    }

    pub fn repaint(&self) {
        self.view.repaint_all();
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.panel.orderOut(None);
        self.panel.close();
        // It may be in the middle of telling about the click that closed it, and has to be there until it is done.
        // When the program ends, there is nothing left that could keep it.
        let kept = GONE.try_with(|gone| gone.borrow_mut().push((self.panel.clone(), self.view.clone())));
        if kept.is_ok() {
            event_loop::post(|| drop(GONE.take()));
        }
    }
}
