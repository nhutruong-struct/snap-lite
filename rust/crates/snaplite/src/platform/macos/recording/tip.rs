//! The tooltip of the bar shown while recording. It looks like the one of the bar before, and clicks go through it.

use std::cell::RefCell;

use objc2_core_foundation::CGRect;
use snaplite_core::bar;
use snaplite_core::geometry::Rect;
use snaplite_core::overlay::painter;
use snaplite_core::pixels::Bitmap;

use super::super::pane::{Look, Pane};
use super::super::view::Owner;

struct Tip {
    text: String,
    size: Rect,
    scale: f32,
    frame: CGRect,
    pane: Pane,
}

thread_local!(static TIP: RefCell<Option<Tip>> = const { RefCell::new(None) });

struct Shown;

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        TIP.with_borrow(|tip| {
            let (Some(tip), s) = (tip, &mut to.surface_for(area)) else { return };
            s.fill(area, bar::FILL);
            painter::label(s, &tip.text, tip.size, tip.scale);
        });
    }
}

/// Makes its window, which is only shown and hidden from then on. Returns its number, by which it is left out of the video.
pub fn prepare() -> isize {
    let pane = Pane::new(Box::new(Shown), CGRect::ZERO, Look { radius: 6.0, ignores_mouse: true, ..Look::default() });
    let number = pane.panel.windowNumber();
    TIP.set(Some(Tip { text: String::new(), size: Rect::default(), scale: 1.0, frame: CGRect::ZERO, pane }));
    number
}

/// `size` is in pixels from its own corner, `frame` where that is for AppKit.
pub fn show(text: &str, size: Rect, frame: CGRect, scale: f32) {
    let changed = TIP.with_borrow_mut(|tip| {
        let tip = tip.as_mut().filter(|t| t.text != text || t.frame != frame)?;
        (tip.text, tip.size, tip.frame, tip.scale) = (text.to_owned(), size, frame, scale);
        Some((tip.pane.panel.clone(), tip.pane.view.clone()))
    });
    if let Some((panel, view)) = changed {
        panel.setFrame_display(frame, false);
        view.repaint_all();
        panel.orderFrontRegardless();
    }
}

pub fn hide() {
    let panel = TIP.with_borrow_mut(|tip| {
        let tip = tip.as_mut().filter(|t| !t.text.is_empty())?;
        tip.text.clear();
        Some(tip.pane.panel.clone())
    });
    if let Some(panel) = panel {
        panel.orderOut(None);
    }
}
