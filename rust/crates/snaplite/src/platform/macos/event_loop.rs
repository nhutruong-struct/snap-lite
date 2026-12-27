//! Work that other threads hand over to the main thread, and timers. The loop itself is that of AppKit.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{CFRunLoop, CGPoint, kCFRunLoopCommonModes};
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};

use super::main_thread;

/// Has the main thread do something. May be called from every thread.
///
/// Not by the main queue of Grand Central Dispatch: that one waits while something from it runs, so a dialog that was opened there
/// would hold up everything else. This also goes on while a menu is open.
pub fn post(work: impl FnOnce() + Send + 'static) {
    let Some(main) = CFRunLoop::main() else { return };
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            autoreleasepool(|_| work());
        }
    });
    // SAFETY: the name of the mode is a string, and the block is called once, on the main thread.
    unsafe { main.perform_block(kCFRunLoopCommonModes.map(|m| m.as_ref()), Some(&block)) };
    main.wake_up();
}

/// AppKit lets go of what it used for a moment only when the next event comes, which can take hours. This is one.
pub fn let_go() {
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        CGPoint::ZERO,
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        0,
        0,
        0,
    );
    if let Some(event) = event {
        NSApplication::sharedApplication(main_thread()).postEvent_atStart(&event, false);
    }
}

/// Something that happens later, once. Starting it again puts it off.
pub struct Timer(RefCell<Option<Retained<NSTimer>>>);

impl Timer {
    pub const fn new() -> Self {
        Self(RefCell::new(None))
    }

    pub fn start(&self, ms: u32, work: impl FnOnce() + 'static) {
        self.stop();
        let work = Cell::new(Some(work));
        let block = RcBlock::new(move |_: NonNull<NSTimer>| {
            if let Some(work) = work.take() {
                autoreleasepool(|_| work());
            }
        });
        // SAFETY: timers are only used on the main thread, whose loop calls the block.
        let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(ms as f64 / 1000.0, false, &block) };
        // SAFETY: the name of the mode is what macOS says it is.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        self.0.replace(Some(timer));
    }

    pub fn stop(&self) {
        if let Some(timer) = self.0.take() {
            timer.invalidate();
        }
    }
}
