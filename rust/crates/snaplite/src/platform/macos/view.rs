//! A view that SnapLite paints itself, and that tells about mouse, keys and text; and the panel around it.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSColorSpace, NSCursor, NSCursorFrameResizeDirections, NSCursorFrameResizePosition, NSEvent,
    NSEventModifierFlags, NSImage, NSPanel, NSResponder, NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSViewLayerContentsRedrawPolicy, NSWindow, NSWindowAnimationBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGEvent;
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSPoint, NSRange, NSRangePointer, NSRect, NSString, NSUInteger,
};
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Cursor;
use snaplite_core::pixels::Bitmap;
use snaplite_core::vietnamese::Composed;

use super::frames::Frames;
use super::keys::{self, Press};
use super::{main_thread, picture};

/// Points of a smooth scroll that are as much as one step of a wheel.
const STEP: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    Move,
    Down,
    Up,
    RightUp,
    /// Up is more than zero.
    Wheel(i32),
    /// It is not over the view any more.
    Left,
}

/// Where the mouse was, and what was held down.
#[derive(Clone, Copy, Debug)]
pub struct At {
    /// In points on the whole screen, as macOS says it.
    pub screen: CGPoint,
    /// In pixels of the view.
    pub view: Point,
    pub shift: bool,
    /// Whether ⌘ or Control was held down.
    pub command: bool,
    /// The second click of a double click is 2.
    pub clicks: isize,
}

/// What is being typed, as input methods want to know it.
pub struct Typing {
    pub text: String,
    /// In bytes.
    pub caret: usize,
    /// How many bytes before the caret the input method is still working on.
    pub draft: usize,
}

/// Whom a view belongs to. Everything is called on the main thread.
pub trait Owner {
    /// Fills the top left part of a picture with an area of the view, in its pixels.
    fn paint(&self, area: Rect, to: &mut Bitmap);
    /// An area has been painted, in one or more parts.
    fn painted(&self) {}
    fn mouse(&self, _what: Mouse, _at: At) {}
    /// Returns whether the key meant something.
    fn key(&self, _press: Press) -> bool {
        false
    }
    /// `None` while nothing is typed: letters are shortcuts then, and an input method would swallow them.
    fn typing(&self) -> Option<Typing> {
        None
    }
    /// Puts a text in the place of a part of what is typed, from and to a byte.
    fn write(&self, _part: Range<usize>, _text: &str, _is_draft: bool) {}
    /// Where the next letter goes, for windows of AppKit.
    fn caret(&self) -> CGRect {
        CGRect::ZERO
    }
    /// The keys go to its window now, or not any more.
    fn activated(&self, _on: bool) {}
    /// Light became dark, or the window came to a display with another number of pixels for each point.
    fn looks_changed(&self) {}
}

pub struct Inside {
    owner: Box<dyn Owner>,
    /// Whether what is below is seen at its round corners.
    is_round: bool,
    /// Whether the button that is down counts as the right one, because Control was held.
    is_right: Cell<bool>,
    /// What a smooth scroll has moved since the last step.
    wheel: Cell<f64>,
    /// What a program for typing Vietnamese has made of the keys.
    composed: RefCell<Composed>,
    /// What has to be painted again, in pixels.
    dirty: RefCell<Vec<Rect>>,
    frames: RefCell<Frames>,
}

define_class!(
    // SAFETY: a view may have subclasses, and this one does nothing when it goes.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Inside]
    #[name = "SnapLiteView"]
    pub struct View;

    unsafe impl NSObjectProtocol for View {}

    impl View {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            !self.ivars().is_round
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(wantsUpdateLayer))]
        fn wants_update_layer(&self) -> bool {
            true
        }

        #[unsafe(method(updateLayer))]
        fn update_layer(&self) {
            self.draw();
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.tell(Mouse::Move, event);
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.tell(Mouse::Move, event);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, event: &NSEvent) {
            self.tell(Mouse::Left, event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.tell(Mouse::Move, event);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let is_right = event.modifierFlags().contains(NSEventModifierFlags::Control);
            self.ivars().is_right.set(is_right);
            if !is_right {
                self.tell(Mouse::Down, event);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.tell(if self.ivars().is_right.take() { Mouse::RightUp } else { Mouse::Up }, event);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _: &NSEvent) {}

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.tell(Mouse::RightUp, event);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let by = event.scrollingDeltaY();
            let steps = if event.hasPreciseScrollingDeltas() {
                let all = self.ivars().wheel.get() + by / STEP;
                self.ivars().wheel.set(all.fract());
                all.trunc()
            } else if by == 0.0 {
                0.0
            } else {
                by.signum() // macOS makes more of it the faster the wheel turns
            };
            if steps != 0.0 {
                self.tell(Mouse::Wheel(steps as i32), event);
            }
        }

        /// Everything with ⌘ comes here first. Without a menu for that, nobody else would take ⌘C.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            event.modifierFlags().contains(NSEventModifierFlags::Command) && self.ivars().owner.key(keys::press(event))
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            self.ivars().owner.looks_changed();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            self.repaint_all();
            self.ivars().owner.looks_changed();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if self.ivars().owner.typing().is_some() {
                self.interpretKeyEvents(&NSArray::from_slice(&[event]));
            } else {
                // Given back before the key does something, which may open a dialog that waits for keys itself.
                let press = keys::press_behind(event, &mut self.ivars().composed.borrow_mut());
                self.ivars().owner.key(press);
            }
        }
    }

    unsafe impl NSTextInputClient for View {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, part: NSRange) {
            self.write(string, part, false);
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, string: &AnyObject, _: NSRange, part: NSRange) {
            self.write(string, part, true);
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command(&self, command: Sel) {
            if let Some(press) = command.name().to_str().ok().and_then(keys::press_of) {
                self.ivars().owner.key(press);
            }
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            if let Some(t) = self.ivars().owner.typing().filter(|t| t.draft > 0) {
                let draft = t.caret - t.draft..t.caret;
                self.ivars().owner.write(draft.clone(), &t.text[draft], false);
            }
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            self.ivars().owner.typing().map_or(NOWHERE, |t| in_units(&t.text, t.caret..t.caret))
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let typing = self.ivars().owner.typing().filter(|t| t.draft > 0);
            typing.map_or(NOWHERE, |t| in_units(&t.text, t.caret - t.draft..t.caret))
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.ivars().owner.typing().is_some_and(|t| t.draft > 0)
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring(&self, part: NSRange, actual: NSRangePointer) -> Option<Retained<NSAttributedString>> {
            self.text_of(part).map(|(text, found)| {
                // SAFETY: it is null or there is room for the answer.
                if let Some(actual) = unsafe { actual.as_mut() } {
                    *actual = found;
                }
                text
            })
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect(&self, _: NSRange, _: NSRangePointer) -> NSRect {
            self.ivars().owner.caret()
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index(&self, _: NSPoint) -> NSUInteger {
            NSNotFound as NSUInteger
        }
    }
);

const NOWHERE: NSRange = NSRange { location: NSNotFound as usize, length: 0 };

/// macOS counts characters in halves of UTF-16.
fn in_units(text: &str, part: Range<usize>) -> NSRange {
    let units = |s: &str| s.encode_utf16().count();
    NSRange::new(units(&text[..part.start]), units(&text[part]))
}

/// The same back. What is past the end is cut off; `None` if it begins nowhere.
fn in_bytes(text: &str, part: NSRange) -> Option<Range<usize>> {
    if part.location == NOWHERE.location {
        return None;
    }
    let byte_at = |unit: usize| {
        let mut units = 0;
        let found = text.char_indices().find(|(_, c)| {
            let is_there = units >= unit;
            units += c.len_utf16();
            is_there
        });
        found.map_or(text.len(), |f| f.0)
    };
    Some(byte_at(part.location)..byte_at(part.location.saturating_add(part.length)))
}

impl View {
    pub fn new(owner: Box<dyn Owner>, frame: CGRect) -> Retained<Self> {
        Self::rounded(owner, frame, 0.0)
    }

    /// One whose corners are cut off, so many points.
    pub fn rounded(owner: Box<dyn Owner>, frame: CGRect, radius: f64) -> Retained<Self> {
        let is_round = radius > 0.0;
        let inside = Inside {
            owner,
            is_round,
            is_right: Cell::new(false),
            wheel: Cell::new(0.0),
            composed: RefCell::default(),
            dirty: RefCell::default(),
            frames: RefCell::default(),
        };
        let this = Self::alloc(main_thread()).set_ivars(inside);
        // SAFETY: that is how a view is made.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setWantsLayer(true);
        this.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::OnSetNeedsDisplay);
        // Also while another app is the active one.
        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the view is the owner of the area, and lives as long as it.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), CGRect::ZERO, options, Some(&this), None)
        };
        this.addTrackingArea(&area);
        if let Some(layer) = this.layer().filter(|_| is_round) {
            layer.setCornerRadius(radius);
            layer.setMasksToBounds(true);
        }
        this
    }

    /// Pixels for each point.
    pub fn scale(&self) -> f64 {
        self.window().map_or(1.0, |w| w.backingScaleFactor())
    }

    /// In pixels.
    pub fn size(&self) -> Rect {
        let (scale, all) = (self.scale(), self.bounds());
        Rect::new(0, 0, (all.size.width * scale).round() as i32, (all.size.height * scale).round() as i32)
    }

    /// Everything has to be painted again.
    pub fn repaint_all(&self) {
        self.repaint(self.size());
    }

    /// Something in it, for windows of AppKit.
    pub fn on_screen(&self, area: Rect) -> CGRect {
        let inside = self.convertRect_toView(in_points(area, self.scale()), None);
        self.window().map_or(CGRect::ZERO, |w| w.convertRectToScreen(inside))
    }

    pub fn activated(&self, on: bool) {
        self.ivars().owner.activated(on);
    }

    /// An area has to be painted again, in pixels of the view.
    pub fn repaint(&self, area: Rect) {
        self.ivars().dirty.borrow_mut().push(area);
        self.setNeedsDisplay(true);
    }

    fn draw(&self) {
        let (inside, Some(layer)) = (self.ivars(), self.layer()) else { return };
        let mut frames = inside.frames.borrow_mut();
        let shown = frames.next(self.size(), inside.dirty.take(), |area, to| inside.owner.paint(area, to));
        if let Some(frame) = shown {
            // SAFETY: a layer takes surfaces as its contents.
            unsafe { layer.setContents(Some(frame.as_ref())) };
            inside.owner.painted();
        }
    }

    fn tell(&self, what: Mouse, event: &NSEvent) {
        // Where the mouse was then, not where it is by now: a fast stroke keeps its shape.
        let at = event.CGEvent().map(|e| CGEvent::location(Some(&e)));
        let at = at.unwrap_or_else(|| CGEvent::location(CGEvent::new(None).as_deref()));
        let (inside, scale) = (self.convertPoint_fromView(event.locationInWindow(), None), self.scale());
        let view = Point::new((inside.x * scale).floor() as i32, (inside.y * scale).floor() as i32);
        let held = event.modifierFlags();
        let command = held.intersects(NSEventModifierFlags::Command | NSEventModifierFlags::Control);
        // Other events have no number of clicks, and AppKit throws when it is asked for one.
        let clicks = if matches!(what, Mouse::Down | Mouse::Up) { event.clickCount() } else { 0 };
        self.ivars().owner.mouse(what, At { screen: at, view, shift: held.contains(NSEventModifierFlags::Shift), command, clicks });
    }

    /// A part of what is typed, and which part that really is.
    fn text_of(&self, part: NSRange) -> Option<(Retained<NSAttributedString>, NSRange)> {
        let t = self.ivars().owner.typing()?;
        let bytes = in_bytes(&t.text, part)?;
        let text = NSAttributedString::initWithString(NSAttributedString::alloc(), &NSString::from_str(&t.text[bytes.clone()]));
        Some((text, in_units(&t.text, bytes)))
    }

    /// From an input method, or from the keys if there is none.
    fn write(&self, string: &AnyObject, part: NSRange, is_draft: bool) {
        let text = string.downcast_ref::<NSAttributedString>().map(NSAttributedString::string);
        let Some(text) = text.or_else(|| string.downcast_ref::<NSString>().map(NSString::copy_of)) else { return };
        let Some(t) = self.ivars().owner.typing() else { return };
        // Unless it says something else, the draft is what a new text replaces.
        let part = in_bytes(&t.text, part).unwrap_or(t.caret - t.draft..t.caret);
        self.ivars().owner.write(part, &text.to_string(), is_draft);
    }

    /// What the input method was working on is a part of the text now, because the user went elsewhere: it has to forget it.
    pub fn leave_draft(&self) {
        if let Some(context) = self.inputContext() {
            context.discardMarkedText();
        }
    }
}

trait CopyOf {
    fn copy_of(&self) -> Retained<NSString>;
}

impl CopyOf for NSString {
    fn copy_of(&self) -> Retained<NSString> {
        NSString::from_str(&self.to_string())
    }
}

fn in_points(r: Rect, scale: f64) -> CGRect {
    let points = |v: i32| v as f64 / scale;
    CGRect::new(CGPoint::new(points(r.l), points(r.t)), CGSize::new(points(r.width()), points(r.height())))
}

define_class!(
    // SAFETY: a panel may have subclasses, and this one does nothing when it goes.
    #[unsafe(super(NSPanel, NSWindow, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnapLitePanel"]
    pub struct Panel;

    impl Panel {
        /// Without a frame around it, a window gets no keys unless it says that it wants them.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            !self.ignoresMouseEvents()
        }

        #[unsafe(method(becomeKeyWindow))]
        fn become_key(&self) {
            // SAFETY: the method takes nothing and returns nothing.
            let _: () = unsafe { msg_send![super(self), becomeKeyWindow] };
            self.tell_active(true);
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            self.tell_active(false);
        }
    }
);

impl Panel {
    fn tell_active(&self, on: bool) {
        if let Some(view) = self.contentView().and_then(|v| v.downcast::<View>().ok()) {
            view.activated(on);
        }
    }

    /// A panel without anything around it. It gets the keys without making SnapLite the active app, so that the app in front keeps
    /// its open menus.
    pub fn new(frame: CGRect, view: &View) -> Retained<Self> {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let this = Self::alloc(main_thread()).set_ivars(());
        // SAFETY: that is how a panel is made. Whoever has it, not AppKit, gives it back.
        let this: Retained<Self> = unsafe {
            let buffered = NSBackingStoreType::Buffered;
            let this: Retained<Self> =
                msg_send![super(this), initWithContentRect: frame, styleMask: style, backing: buffered, defer: false];
            this.setReleasedWhenClosed(false);
            this
        };
        this.setFrame_display(frame, false);
        this.setHidesOnDeactivate(false);
        this.setAnimationBehavior(NSWindowAnimationBehavior::None);
        // The pixels that SnapLite paints are meant in this space.
        this.setColorSpace(Some(&NSColorSpace::sRGBColorSpace()));
        if view.ivars().is_round {
            this.setOpaque(false);
            this.setBackgroundColor(Some(&NSColor::clearColor()));
        }
        this.setContentView(Some(view));
        this.makeFirstResponder(Some(view));
        this
    }
}

/// `NSCursor::hide` counts how often it is called and works only for the app in front, so this is one that has nothing in it.
fn empty_cursor() -> Retained<NSCursor> {
    thread_local!(static EMPTY: Option<Retained<NSCursor>> = {
        picture::image_of(Bitmap::new(1, 1), true).map(|image| {
            let image = NSImage::initWithCGImage_size(NSImage::alloc(), &image, CGSize::new(1.0, 1.0));
            NSCursor::initWithImage_hotSpot(NSCursor::alloc(), &image, NSPoint::ZERO)
        })
    });
    EMPTY.with(Clone::clone).unwrap_or_else(NSCursor::crosshairCursor)
}

pub fn set_cursor(cursor: Cursor) {
    let resize = |position| NSCursor::frameResizeCursorFromPosition_inDirections(position, NSCursorFrameResizeDirections::All);
    let cursor = match cursor {
        Cursor::None => empty_cursor(),
        Cursor::Arrow => NSCursor::arrowCursor(),
        Cursor::Cross => NSCursor::crosshairCursor(),
        Cursor::Hand => NSCursor::pointingHandCursor(),
        Cursor::Move => NSCursor::openHandCursor(),
        Cursor::SizeNS => resize(NSCursorFrameResizePosition::Top),
        Cursor::SizeWE => resize(NSCursorFrameResizePosition::Left),
        Cursor::SizeNWSE => resize(NSCursorFrameResizePosition::TopLeft),
        Cursor::SizeNESW => resize(NSCursorFrameResizePosition::TopRight),
        Cursor::Text => NSCursor::IBeamCursor(),
    };
    cursor.set();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_a_text_are_the_same_in_bytes_and_in_the_units_of_macos() {
        let text = "Việt 😀 日本";
        let all = text.char_indices().map(|c| c.0).chain([text.len()]).collect::<Vec<_>>();
        for (i, &start) in all.iter().enumerate() {
            for &end in &all[i..] {
                assert_eq!(in_bytes(text, in_units(text, start..end)), Some(start..end));
            }
        }
        assert_eq!(in_units(text, 0..text.len()).length, 10);
        assert_eq!(in_bytes(text, NOWHERE), None);
        assert_eq!(in_bytes("abc", NSRange::new(1, 99)), Some(1..3));
        assert_eq!(in_bytes("abc", NSRange::new(7, 1)), Some(3..3));
    }
}
