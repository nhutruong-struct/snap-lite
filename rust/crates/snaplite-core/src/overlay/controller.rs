//! All behaviour of the capture overlay. It knows nothing about windows: it is told what mouse and keyboard do, and whoever
//! owns the window then fetches what to repaint, which pointer to show and what else is to be done.

use std::ops::Range;

use crate::bar;
use crate::corners::{Corners, Cutout};
use crate::geometry::{Point, Rect, scaled};
use crate::input::{Cursor, Held, Key};
use crate::pixels::{Bitmap, Surface};
use crate::recording::setup::RecordingSetup;
use crate::stamp::Stamp;
use crate::strings;
use crate::text::{self, Font};
use crate::watermark::Watermark;

use super::brush::Brush;
use super::buttons::{self, Button, ButtonId};
use super::crosshair::Crosshair;
use super::flyout::{self, Flyout};
use super::history::{History, MarkId};
use super::magnifier;
use super::painter::{self, ToolbarState};
use super::palette::{COLORS, Palette, WIDTHS};
use super::record_bar::{self, RecordBar};
use super::selection::{Edge, HitZone, Selection};
use super::shapes::{Form, Shape, Sign};
use super::start_bar::StartBar;
use super::text_editor::TextEditor;
use super::toolbar::{self, Toolbar};
use super::{AppWindow, DrawingStyle, Monitor, monitor_at};

const MIN_WIDTH: i32 = 1;
const MAX_WIDTH: i32 = 20;

/// What the owner of the window has to do. Areas are in image coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Look for the regions of an app at a point and report them with [`Overlay::regions_found`].
    FindRegions(AppWindow, Point),
    /// Find out which corners a window has and report them with [`Overlay::corners_found`], at the latest before the picture is
    /// copied or saved. It was selected, or a part of it.
    FindCorners(AppWindow),
    /// Call [`Overlay::insert_text`] with the text on the clipboard.
    Paste,
    /// Put the text on the clipboard and, if that worked, call [`Overlay::color_copied`].
    CopyColor(String),
    Copy(Rect),
    Save(Rect),
    /// Close the overlay and leave the area where it is, in a small window that stays in front.
    Pin(Rect),
    /// Close the overlay and look at the area while the user scrolls it, for one long picture.
    Scroll(Rect),
    /// Close the overlay and record the area.
    Record(Rect),
    /// Close the overlay, save the picture of this monitor and copy it.
    Screen(Rect),
    /// The user changed what goes into the video.
    SetupChanged(RecordingSetup),
    Close,
}

/// What an overlay is opened with, besides the picture of the screen.
#[derive(Default)]
pub struct Options {
    /// From front to back; a click selects one.
    pub windows: Vec<AppWindow>,
    /// Set to choose an area to record: no drawing tools, but what goes into the video.
    pub setup: Option<RecordingSetup>,
    /// Set to choose nothing but a monitor, which a click captures at once: whether its taskbar belongs to the picture.
    pub screens: Option<bool>,
    /// The area of the capture before, to choose it again; empty if there is none.
    pub last: Rect,
    /// Whether the screen can be looked at again and again, for long pictures.
    pub scrolls: bool,
    /// Whether the pixels at the mouse are shown enlarged while choosing.
    pub magnify: bool,
    /// The date and time that the picture will have, shown at the selection already.
    pub stamp: Option<Stamp>,
    /// What the picture will have all over it, shown at the selection while it is not being changed.
    pub watermark: Watermark,
    /// Whether the system says nothing of clicks in other windows, so that there is nothing to choose about them for a video.
    pub clicks_unknown: bool,
}

#[derive(Default, PartialEq)]
struct Label {
    text: String,
    rect: Rect,
}

/// Where the user has to aim at a pixel: what helps with it belongs on this monitor.
struct Aim {
    monitor: Rect,
    scale: f32,
    /// Nothing is selected yet.
    is_choosing: bool,
}

/// What a press means for the marks already drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    /// On the button that deletes the chosen mark: it goes when the button is let go over it.
    Delete,
    /// The mark follows the mouse. `by` is how far it has come so far.
    Move { id: MarkId, from: Point, by: Point },
    /// Drawing has begun, but a click without a drag chooses this mark instead, or with none only lets go of the chosen one.
    /// A text begins only when the button is let go after a drag.
    Click { mark: Option<MarkId>, at: Point },
}

/// The enlarged pixels, if they are shown.
#[derive(Clone, Copy, Default, PartialEq)]
struct Lens {
    rect: Rect,
    /// The pixel in the middle.
    at: Point,
    scale: f32,
    hint: bool,
    copied: bool,
    quadrant: magnifier::Quadrant,
}

pub struct Overlay {
    image: Bitmap,
    style: DrawingStyle,
    monitors: Vec<Monitor>,
    windows: Vec<AppWindow>,
    last: Rect,
    scrolls: bool,
    magnify: bool,
    stamp: Option<Stamp>,
    watermark: Watermark,
    setup: Option<RecordingSetup>,
    screens: Option<bool>,
    clicks_unknown: bool,

    selection: Selection,
    history: History,
    tool: Option<ButtonId>,
    hover: Option<ButtonId>,
    pressed: Option<ButtonId>,
    drawing: Option<Shape>,
    typing: Option<TextEditor>,
    /// The mark that was clicked: it has a frame and a button that deletes it, and the keys move it.
    chosen: Option<MarkId>,
    grab: Option<Grab>,
    /// The mouse is over the button that deletes the chosen mark.
    over_delete: bool,
    start: Option<StartBar>,
    toolbar: Option<Toolbar>,
    record_bar: Option<RecordBar>,
    palette: Option<Palette>,
    flyout: Option<Flyout>,
    label: Label,
    tip: Label,
    lens: Lens,
    crosshair: Crosshair,
    /// As it is painted.
    brush: Option<Brush>,
    /// Where a colour was copied last.
    copied_at: Option<Point>,
    mouse: Point,
    /// Of the monitor with the selection or the target.
    monitor: Rect,
    scale: f32,
    /// The window or the region in it that a click would select.
    target: Rect,
    window: AppWindow,
    /// The window that was selected, or a part of it, what that selected, and its corners once they are known.
    clicked: Option<(AppWindow, Rect, Corners)>,
    /// The window under the mouse and the regions in it that contain the mouse, from large to small.
    regions: Vec<Rect>,
    /// How far the user turned the wheel away from the region that was suggested; below zero is larger.
    zoom: i32,

    dirty: Vec<Rect>,
    requests: Vec<Request>,
}

impl Overlay {
    pub fn new(image: Bitmap, style: DrawingStyle, monitors: Vec<Monitor>, options: Options) -> Self {
        Self {
            style,
            monitors,
            windows: options.windows,
            last: options.last.intersect(image.bounds()),
            scrolls: options.scrolls,
            magnify: options.magnify,
            stamp: options.stamp,
            watermark: options.watermark,
            setup: options.setup,
            screens: options.screens,
            clicks_unknown: options.clicks_unknown,
            selection: Selection::new(image.bounds()),
            history: History::default(),
            tool: None,
            hover: None,
            pressed: None,
            drawing: None,
            typing: None,
            chosen: None,
            grab: None,
            over_delete: false,
            start: None,
            toolbar: None,
            record_bar: None,
            palette: None,
            flyout: None,
            label: Label::default(),
            tip: Label::default(),
            lens: Lens::default(),
            crosshair: Crosshair::default(),
            brush: None,
            copied_at: None,
            mouse: Point::default(),
            monitor: Rect::default(),
            scale: 1.0,
            target: Rect::default(),
            window: AppWindow::default(),
            clicked: None,
            regions: Vec::new(),
            zoom: 0,
            dirty: Vec::new(),
            requests: Vec::new(),
            image,
        }
    }

    // ---- what the owner of the window fetches

    /// The areas that have to be painted again.
    pub fn take_dirty(&mut self) -> std::vec::Drain<'_, Rect> {
        // Here, as this is asked for after everything that can change it: the mouse, keys, the wheel, a tool or a colour.
        let brush = self.wanted_brush();
        if brush != self.brush {
            let was = std::mem::replace(&mut self.brush, brush);
            [was, brush].into_iter().flatten().for_each(|b| self.invalidate(b.bounds()));
        }
        self.dirty.drain(..)
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// The pointer that fits where the mouse is.
    pub fn cursor(&self) -> Cursor {
        if self.crosshair.is_shown() || self.is_drawing_here() {
            return Cursor::None;
        }
        self.usual_cursor()
    }

    /// Whether a drag draws, or would begin to. SnapLite paints the pointer then.
    fn is_drawing_here(&self) -> bool {
        self.drawing.is_some() || self.tool.is_some() && self.usual_cursor() == Cursor::Cross
    }

    fn wanted_brush(&self) -> Option<Brush> {
        if !self.is_drawing_here() {
            return None;
        }
        // The tip of an arrow or the corner of a box shows where the mouse is, and is better seen without a ring around it.
        let ends_here = self.drawing.as_ref().or_else(|| self.history.last()).is_some_and(|shape| shape.ends_at(self.mouse));
        if ends_here && self.selection.rect().contains(self.mouse) {
            return None;
        }
        let fits = |shape: &Shape| Brush::of(shape, self.mouse, self.scale);
        match &self.drawing {
            Some(shape) => Some(fits(shape)),
            None => self.new_shape(self.mouse, self.tool?).as_ref().map(fits),
        }
    }

    fn usual_cursor(&self) -> Cursor {
        if self.screens.is_some() {
            return Cursor::Hand;
        }
        match self.grab {
            Some(Grab::Move { .. }) => return Cursor::Move,
            Some(Grab::Delete) => return Cursor::Hand,
            _ => {}
        }
        let p = self.mouse;
        if !self.is_busy() {
            if self.popup_panel().is_some_and(|x| x.contains(p)) || self.button_at(p).is_some() || self.over_delete {
                return Cursor::Hand;
            }
            if self.is_on_bar(p) {
                return Cursor::Arrow;
            }
        }
        let zone = self.zone_at(p);
        // What a drag would move: the chosen mark, or with no tool any mark.
        if zone == HitZone::Inside
            && !self.is_busy()
            && let Some(mark) = self.mark_at(p)
        {
            if self.chosen == Some(mark) {
                return Cursor::Move;
            }
            if self.tool.is_none() {
                return Cursor::Hand;
            }
        }
        match zone {
            HitZone::Outside if self.tool.is_none() => Cursor::Cross,
            HitZone::Outside => Cursor::Arrow,
            HitZone::Inside => match self.tool {
                None => Cursor::Move,
                Some(ButtonId::Text) => Cursor::Text,
                Some(_) => Cursor::Cross,
            },
            HitZone::Border { y: Edge::None, .. } => Cursor::SizeWE,
            HitZone::Border { x: Edge::None, .. } => Cursor::SizeNS,
            HitZone::Border { x, y } if x == y => Cursor::SizeNWSE,
            HitZone::Border { .. } => Cursor::SizeNESW,
        }
    }

    /// Colour, width and tools, as the user left them.
    pub fn style(&self) -> DrawingStyle {
        self.style
    }

    pub fn image(&self) -> &Bitmap {
        &self.image
    }

    pub fn selection(&self) -> Rect {
        self.selection.rect()
    }

    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    /// Where the window of an input method belongs.
    pub fn caret_position(&self) -> Point {
        self.typing.as_ref().map_or(Point::default(), TextEditor::caret_position)
    }

    /// Lets the picture be copied with the watermark and the date and time in it, if there are to be any.
    pub fn with_stamp<R>(&mut self, area: Rect, copy: impl FnOnce(&Bitmap) -> R) -> R {
        self.with_corners(area, |image, _| copy(image))
    }

    /// The round corners of the window that was clicked, if the area is what that selected.
    pub fn corners_in(&self, area: Rect) -> Corners {
        self.clicked.as_ref().filter(|c| c.1 == area).map(|c| c.2.clone()).unwrap_or_default()
    }

    /// The same, and tells what lies outside the round corners of the window that was clicked. What was drawn there stays.
    pub fn with_corners<R>(&mut self, area: Rect, copy: impl FnOnce(&Bitmap, &Cutout) -> R) -> R {
        let scale = monitor_at(&self.monitors, area).scale;
        let mut cutout = self.corners_in(area).cut(&self.image, area);
        cutout.keep(|p| self.history.is_drawn_on(&self.image, p));
        self.watermark.fit(area, scale);
        let stamp = &mut self.stamp;
        self.watermark.while_on(&mut self.image, |image| match stamp {
            Some(stamp) => {
                stamp.fit(area, scale);
                let before = cutout.colors(image);
                stamp.while_on(image, |image| {
                    let stamped: Vec<Point> = before.iter().filter(|(p, c)| image.at(*p) != *c).map(|(p, _)| *p).collect();
                    cutout.keep(|p| stamped.contains(&p));
                    copy(image, &cutout)
                })
            }
            None => copy(image, &cutout),
        })
    }

    fn is_busy(&self) -> bool {
        self.selection.is_dragging() || self.drawing.is_some() || self.grab.is_some()
    }

    fn text_size(&self) -> i32 {
        ((self.style.width * 4 + 8) as f32 * self.scale) as i32
    }

    fn tool_color(&self) -> u32 {
        if self.tool == Some(ButtonId::Marker) { self.style.marker_color } else { self.style.color }
    }

    // ---- mouse

    pub fn mouse_down(&mut self, p: Point) {
        if self.screens.is_some() {
            self.pressed = Some(ButtonId::FullScreen);
            return self.aim_at_monitor(p);
        }
        self.press(p);
        self.update_aim();
    }

    fn press(&mut self, p: Point) {
        self.mouse = p;
        self.update_start(); // a tap on a touch screen comes without a move before it
        if self.palette.as_ref().is_some_and(|x| x.panel.contains(p)) {
            return self.pick_from_palette(p);
        }
        if let Some(list) = self.flyout.as_ref().filter(|x| x.panel.contains(p)) {
            if let Some(tool) = list.tool_at(p) {
                self.set_tool(Some(tool));
            }
            return;
        }
        self.pressed = self.button_at(p);
        if self.pressed.is_some() {
            return;
        }
        self.close_popup();
        if self.is_on_bar(p) {
            return;
        }
        if self.delete_button().is_some_and(|r| r.contains(p)) {
            self.grab = Some(Grab::Delete);
            return;
        }

        let zone = self.zone_at(p);
        if let Some(typing) = &self.typing {
            if typing.bounds().contains(p) {
                return;
            }
            self.commit_text();
        }
        self.set_tip(Label::default());

        let mark = if zone == HitZone::Inside { self.mark_at(p) } else { None };
        if let Some(id) = mark.filter(|&id| self.chosen == Some(id) || self.tool.is_none()) {
            self.choose(Some(id));
            self.grab = Some(Grab::Move { id, from: p, by: Point::default() });
            return;
        }
        // A click on a mark chooses it, and a click elsewhere lets go of the chosen one. Both draw nothing.
        let undecided = mark.is_some() || self.chosen.is_some();
        self.choose(None);
        match (zone, self.tool) {
            (HitZone::Inside, Some(tool)) => {
                if undecided {
                    self.grab = Some(Grab::Click { mark, at: p });
                }
                if !(undecided && tool == ButtonId::Text) {
                    self.begin_drawing(p, tool);
                }
            }
            (HitZone::Inside, None) => self.change_selection(|s| s.begin_move(p)),
            (HitZone::Border { x, y }, _) => self.change_selection(|s| s.begin_resize(p, x, y)),
            (HitZone::Outside, None) => self.change_selection(|s| s.begin_new(p)),
            // With a tool picked, a click just outside the selection is a slip, not a request to start over.
            (HitZone::Outside, Some(_)) => {}
        }
    }

    /// `shift` snaps what is drawn to straight lines and squares.
    pub fn mouse_move(&mut self, p: Point, shift: bool) {
        if self.screens.is_some() {
            return self.aim_at_monitor(p);
        }
        self.mouse = p;
        if let Some(Grab::Move { id, from, by }) = self.grab {
            // The point that holds it stays in the selection, so that it can always be reached again.
            let to = self.selection.rect().clamp(p);
            let next = Point::new(to.x - from.x, to.y - from.y);
            self.move_mark(id, next.x - by.x, next.y - by.y);
            self.grab = Some(Grab::Move { id, from, by: next });
        } else if self.selection.is_dragging() {
            self.change_selection(|s| s.drag_to(p));
        } else if let Some(shape) = &mut self.drawing {
            let changed = shape.drag_to(p, shift);
            self.invalidate_in_selection(changed);
        } else if self.grab.is_none() {
            self.update_start();
            self.set_hover(self.button_at(p));
            self.update_over_delete();
            if let Some(popup) = self.popup_panel() {
                self.invalidate(popup);
            }
        }
        self.update_aim();
    }

    pub fn mouse_up(&mut self, p: Point, shift: bool) {
        if self.screens.is_some() {
            self.aim_at_monitor(p);
            if self.pressed.take().is_some() {
                self.capture_monitor();
            }
            return;
        }
        if let Some(id) = self.pressed.take() {
            // Buttons act on release, so the click never lands in the window behind a closed overlay.
            if self.button_at(p) == Some(id) {
                self.run(id);
            }
        } else if self.grab.is_some() {
            self.mouse_move(p, shift);
            self.end_grab(p);
        } else if self.selection.is_dragging() {
            // They are gone once something is selected.
            let (target, window, mut is_clicked) = (self.target, self.window, false);
            self.change_selection(|s| {
                s.drag_to(p);
                s.end_drag();
                if !s.exists() {
                    s.set(target); // a click, not a drag
                    is_clicked = s.exists();
                }
            });
            if is_clicked {
                self.find_corners(window, target);
            }
        } else if self.drawing.is_some() {
            self.mouse_move(p, shift);
            self.end_drawing();
        }
    }

    /// While a monitor is being chosen, the one with the mouse is lit.
    fn aim_at_monitor(&mut self, p: Point) {
        self.mouse = p;
        let part = self.screens.map_or(Rect::default(), |with_taskbar| self.monitor_with_mouse().part(with_taskbar));
        self.set_target(part.intersect(self.image.bounds()));
        let text = strings::screen_hint();
        self.set_tip(Label { text: text.into(), rect: painter::notice_rect(text, self.target, self.scale) });
    }

    fn capture_monitor(&mut self) {
        if !self.target.is_empty() {
            self.requests.push(Request::Screen(self.target));
        }
    }

    /// A window was selected, or a part of it.
    fn find_corners(&mut self, window: AppWindow, selected: Rect) {
        if window != AppWindow::default() {
            self.clicked = Some((window, selected, Corners::default()));
            self.requests.push(Request::FindCorners(window));
        }
    }

    pub fn corners_found(&mut self, window: isize, mut corners: Corners) {
        let in_front = self.windows.iter().take_while(|w| w.handle != window);
        corners.uncover(|corner| in_front.clone().any(|w| w.bounds.intersects(corner)));
        if let Some(clicked) = self.clicked.as_mut().filter(|c| c.0.handle == window) {
            clicked.2 = corners;
        }
    }

    fn end_drawing(&mut self) {
        if let Some(shape) = self.drawing.take() {
            if shape.is_worth_keeping() {
                self.keep(shape);
            } else {
                self.invalidate_in_selection(shape.bounds());
            }
        }
    }

    fn end_grab(&mut self, p: Point) {
        match self.grab.take() {
            Some(Grab::Delete) => {
                if self.delete_button().is_some_and(|r| r.contains(p)) {
                    self.delete_chosen();
                }
            }
            Some(Grab::Move { id, by, .. }) => {
                self.history.moved(id, by.x, by.y, false);
                self.repaint(Rect::default());
            }
            Some(Grab::Click { mark, at }) => {
                let slop = scaled(3.0, self.scale);
                if (p.x - at.x).abs() <= slop && (p.y - at.y).abs() <= slop {
                    if let Some(shape) = self.drawing.take() {
                        self.invalidate_in_selection(shape.bounds());
                    }
                    self.choose(mark);
                } else if self.drawing.is_some() {
                    self.end_drawing();
                } else if let Some(tool) = self.tool {
                    self.begin_drawing(at, tool); // a text, where the button went down
                }
            }
            None => {}
        }
        self.update_over_delete();
    }

    fn keep(&mut self, shape: Shape) {
        let changed = self.history.apply(&mut self.image, shape);
        self.repaint(changed);
    }

    /// Goes back to choosing what to capture, or closes when nothing is chosen yet. Drawings stay in the image.
    pub fn right_click(&mut self) {
        if self.is_busy() {
            return;
        }
        if !self.selection.exists() {
            return self.requests.push(Request::Close);
        }
        self.commit_text();
        self.choose(None);
        self.tool = None;
        self.change_selection(Selection::clear);
    }

    /// The mouse was taken away mid-drag, for example by a dialog of the system.
    pub fn cancel_drag(&mut self) {
        if let Some(Grab::Move { id, by, .. }) = self.grab.take() {
            self.move_mark(id, -by.x, -by.y);
        }
        if self.selection.is_dragging() {
            self.change_selection(Selection::end_drag);
        }
        if let Some(shape) = self.drawing.take() {
            self.invalidate_in_selection(shape.bounds());
        }
    }

    /// Up is more than zero.
    pub fn wheel(&mut self, steps: i32) {
        if !self.selection.exists() && !self.is_busy() {
            self.zoom_region(steps);
        }
        if self.tool.is_some() && self.drawing.is_none() {
            self.set_width(self.style.width + steps);
        }
    }

    fn begin_drawing(&mut self, p: Point, tool: ButtonId) {
        let Some(shape) = self.new_shape(p, tool) else {
            let size = self.text_size();
            let typing = TextEditor::new(Point::new(p.x, p.y - text::line_height(Font::typed(size)) / 2), self.tool_color(), size);
            self.invalidate_in_selection(typing.bounds());
            self.typing = Some(typing);
            return;
        };
        self.invalidate_in_selection(shape.bounds());
        self.drawing = Some(shape);
    }

    /// What a click with a tool begins. Nothing for a text, which is typed.
    fn new_shape(&self, p: Point, tool: ButtonId) -> Option<Shape> {
        let color = self.tool_color();
        let (width, scale) = (self.style.width as f32, self.scale);
        let stretched = |form: Form| Shape::stretched(form, p, color, width * scale);
        Some(match tool {
            ButtonId::Text => return None,
            ButtonId::Pen => Shape::stroke(p, color, width * scale),
            ButtonId::Marker => Shape::stroke(p, 0x6600_0000 | color & 0xFF_FFFF, (width * 4.0 + 8.0) * scale),
            ButtonId::Step => Shape::Step { center: p, number: self.history.last_step() + 1, color, radius: (width * 1.5 + 9.0) * scale },
            ButtonId::Tick | ButtonId::Cross => {
                let sign = if tool == ButtonId::Tick { Sign::Tick } else { Sign::Cross };
                Shape::Mark { center: p, sign, size: (width * 2.0 + 9.0) * scale }
            }
            ButtonId::Line => stretched(Form::Line),
            ButtonId::Arrow => stretched(Form::Arrow),
            ButtonId::Box => stretched(Form::Box),
            ButtonId::Ellipse => stretched(Form::Ellipse),
            _ => stretched(Form::Pixelate { block: ((width * 2.0 + 6.0) * scale) as i32 }),
        })
    }

    // ---- keyboard

    /// Whether a key that is held down acts again and again. Not those that choose something: their next press has another
    /// meaning, such as Esc, which ends a text and then closes the overlay. Letters of a text come as characters.
    pub fn repeats(key: Key, command: bool) -> bool {
        match key {
            Key::Escape => false,
            Key::Char('Z' | 'Y' | 'V') => command,
            Key::Char(c) => !c.is_ascii_uppercase(),
            _ => true,
        }
    }

    /// Handles a key press; returns false when the key means nothing here.
    pub fn key_down(&mut self, key: Key, held: Held) -> bool {
        if key == Key::Escape {
            if self.is_busy() {
                self.cancel_drag();
            } else if self.popup_panel().is_some() {
                self.close_popup();
            } else if self.typing.is_some() {
                self.commit_text();
            } else if self.chosen.is_some() {
                self.choose(None);
            } else {
                self.requests.push(Request::Close);
            }
            return true;
        }
        if self.screens.is_some() {
            if key == Key::Enter {
                self.capture_monitor();
            }
            return key == Key::Enter;
        }
        if self.is_busy() {
            return false;
        }
        if self.setup.is_some() {
            return self.record_key(key, held);
        }
        if held.command {
            return self.command_key(key, held.shift);
        }
        if self.typing.is_some() {
            return self.text_key(key);
        }
        if self.chosen.is_some() {
            match key {
                Key::Delete | Key::Backspace => return self.done(Self::delete_chosen),
                Key::Left | Key::Right | Key::Up | Key::Down => return self.done(|o| o.nudge_chosen(key, held.shift)),
                _ => {}
            }
        }

        let chosen = self.selection.exists();
        match key {
            Key::Enter => self.copy(),
            Key::Left | Key::Right | Key::Up | Key::Down => self.move_selection(key, held.shift),
            Key::Char(letter) => {
                let tool = match letter {
                    'F' => return self.done(|o| o.select_monitor(true)),
                    'W' => return self.done(|o| o.select_monitor(false)),
                    'A' if !chosen => return self.done(Self::select_window),
                    'C' if !chosen => return self.done(Self::copy_color),
                    'R' if !chosen => return self.done(Self::select_last),
                    'S' if chosen && self.scrolls => return self.done(Self::scroll),
                    'P' => ButtonId::Pen,
                    'L' => ButtonId::Line,
                    'A' => ButtonId::Arrow,
                    'R' => ButtonId::Box,
                    'E' => ButtonId::Ellipse,
                    'N' => ButtonId::Step,
                    'H' => ButtonId::Marker,
                    'T' => ButtonId::Text,
                    'B' => ButtonId::Pixelate,
                    'V' => ButtonId::Tick,
                    'X' => ButtonId::Cross,
                    _ => return false,
                };
                return self.toggle(tool);
            }
            _ => return false,
        }
        true
    }

    fn done(&mut self, what: impl FnOnce(&mut Self)) -> bool {
        what(self);
        true
    }

    /// Choosing what to record: selecting works as usual, but there is nothing to draw, copy or save.
    fn record_key(&mut self, key: Key, held: Held) -> bool {
        let chosen = self.selection.exists();
        match key {
            Key::Char('A') if held.command => self.select_all(),
            _ if held.command => return false,
            Key::Enter => self.record(),
            Key::Left | Key::Right | Key::Up | Key::Down => self.move_selection(key, held.shift),
            Key::Char('A') if !chosen => self.select_window(),
            Key::Char('F') => self.select_monitor(true),
            Key::Char('W') => self.select_monitor(false),
            Key::Char('R') if !chosen => self.select_last(),
            // Only while the bar shows what the key does.
            _ => match record_bar::choice_for(key).filter(|&id| self.record_bar.as_ref().is_some_and(|bar| bar.has(id))) {
                Some(choice) => self.change_setup(choice),
                None => return false,
            },
        }
        true
    }

    fn change_setup(&mut self, choice: ButtonId) {
        let Some(setup) = self.setup else { return };
        let setup = record_bar::change(choice, setup);
        self.setup = Some(setup);
        // All of it: some choices mean nothing in a GIF.
        if let Some(bar) = &self.record_bar {
            self.invalidate(bar.panel);
        }
        self.update_tip();
        self.requests.push(Request::SetupChanged(setup));
    }

    fn record(&mut self) {
        if self.selection.exists() {
            self.requests.push(Request::Record(self.selection.rect()));
        }
    }

    /// Letters typed by the user. Keys that write nothing, such as Enter, come with [`Self::key_down`].
    pub fn type_text(&mut self, text: &str) {
        if !text.is_empty() && !text.contains(char::is_control) {
            self.edit_text(|t| {
                t.compose("");
                t.insert(text);
            });
        }
    }

    /// What an input method has made of the keys so far, or nothing when it is done; then the text comes with [`Self::type_text`].
    pub fn compose(&mut self, text: &str) {
        self.edit_text(|t| t.compose(text));
    }

    /// The same for an input method that says which part it replaces, from and to a byte of [`Self::typed`].
    pub fn replace_typed(&mut self, part: Range<usize>, text: &str, is_draft: bool) {
        if !text.contains(char::is_control) {
            self.edit_text(|t| t.replace(part, text, is_draft));
        }
    }

    /// The text that is being typed, with the caret and how many bytes before it are a draft.
    pub fn typed(&self) -> Option<(&str, usize, usize)> {
        self.typing.as_ref().map(TextEditor::content)
    }

    /// Whether some of the text may still be replaced by the input method. Else it has to forget what it was working on.
    pub fn is_composing(&self) -> bool {
        self.typing.as_ref().is_some_and(TextEditor::is_composing)
    }

    /// Text from the clipboard, which may have several lines.
    pub fn insert_text(&mut self, text: &str) {
        self.edit_text(|t| {
            t.keep_draft();
            t.insert(text);
        });
    }

    pub fn blink_caret(&mut self) {
        if let Some(typing) = &mut self.typing {
            typing.caret_visible = !typing.caret_visible;
            let area = typing.bounds();
            self.invalidate_in_selection(area);
        }
    }

    fn command_key(&mut self, key: Key, shift: bool) -> bool {
        match key {
            Key::Char('C') => self.copy(),
            Key::Char('S') => self.save(),
            Key::Char('P') => self.pin(),
            Key::Char('A') => self.select_all(),
            Key::Char('Z') if shift => self.redo(),
            Key::Char('Z') => self.undo(),
            Key::Char('Y') => self.redo(),
            Key::Char('V') if self.typing.is_some() => self.requests.push(Request::Paste),
            _ => return false,
        }
        true
    }

    fn text_key(&mut self, key: Key) -> bool {
        if self.is_composing() {
            self.edit_text(TextEditor::keep_draft);
        }
        match key {
            Key::Enter => self.edit_text(|t| t.insert("\n")),
            Key::Backspace => self.edit_text(TextEditor::backspace),
            Key::Delete => self.edit_text(TextEditor::delete),
            Key::Left => self.edit_text(TextEditor::left),
            Key::Right => self.edit_text(TextEditor::right),
            Key::Home => self.edit_text(TextEditor::home),
            Key::End => self.edit_text(TextEditor::end),
            _ => return false,
        }
        true
    }

    fn edit_text(&mut self, edit: impl FnOnce(&mut TextEditor)) {
        if let Some(typing) = &mut self.typing {
            let before = typing.bounds();
            edit(typing);
            typing.caret_visible = true;
            let area = before.union(typing.bounds());
            self.invalidate_in_selection(area);
        }
    }

    fn commit_text(&mut self) {
        if let Some(typing) = self.typing.take() {
            self.invalidate_in_selection(typing.bounds());
            if !typing.text().trim().is_empty() {
                self.keep(typing.into_shape());
            }
        }
    }

    // ---- commands

    fn run(&mut self, id: ButtonId) {
        // The buttons that open something close it themselves when it is open.
        if !matches!(id, ButtonId::Color | ButtonId::MorePens | ButtonId::MoreForms | ButtonId::MoreMarks) {
            self.close_popup();
        }
        match id {
            ButtonId::Color => self.toggle_palette(),
            ButtonId::MorePens | ButtonId::MoreForms | ButtonId::MoreMarks => self.toggle_flyout(id),
            ButtonId::Undo => self.undo(),
            ButtonId::Redo => self.redo(),
            ButtonId::Copy => self.copy(),
            ButtonId::Save => self.save(),
            ButtonId::Scroll => self.scroll(),
            ButtonId::Pin => self.pin(),
            ButtonId::Close => self.requests.push(Request::Close),
            ButtonId::Record => self.record(),
            ButtonId::FullScreen => self.select_monitor(true),
            ButtonId::NoTaskbar => self.select_monitor(false),
            ButtonId::LastArea => self.select_last(),
            _ if id >= ButtonId::SystemSound => self.change_setup(id),
            _ => _ = self.toggle(id),
        }
    }

    fn toggle(&mut self, tool: ButtonId) -> bool {
        if !self.selection.exists() {
            return false;
        }
        self.set_tool((self.tool != Some(tool)).then_some(tool));
        true
    }

    fn set_tool(&mut self, tool: Option<ButtonId>) {
        self.commit_text();
        if self.flyout.is_some() {
            self.close_popup();
        }
        self.invalidate_button(self.tool);
        self.tool = tool;
        if let Some(tool) = tool
            && toolbar::remember(&mut self.style.tools, tool)
            && let Some(ui) = &mut self.toolbar
        {
            ui.show(tool);
            self.set_hover(self.button_at(self.mouse)); // it may be on that button
        }
        self.invalidate_button(self.tool);
        self.invalidate_button(Some(ButtonId::Color));
        self.update_label();
    }

    fn copy(&mut self) {
        self.hand_over(Request::Copy);
    }

    fn save(&mut self) {
        self.hand_over(Request::Save);
    }

    fn pin(&mut self) {
        self.hand_over(Request::Pin);
    }

    fn scroll(&mut self) {
        if self.scrolls {
            self.hand_over(Request::Scroll);
        }
    }

    fn hand_over(&mut self, request: fn(Rect) -> Request) {
        if self.selection.exists() {
            self.commit_text();
            self.requests.push(request(self.selection.rect()));
        }
    }

    fn copy_color(&mut self) {
        if !self.lens.rect.is_empty() {
            self.requests.push(Request::CopyColor(magnifier::color_at(&self.image, self.mouse)));
        }
    }

    /// The colour under the mouse is on the clipboard; the magnifier says so.
    pub fn color_copied(&mut self) {
        self.copied_at = Some(self.mouse);
        self.update_aim();
    }

    fn undo(&mut self) {
        if let Some(typing) = self.typing.take() {
            self.invalidate_in_selection(typing.bounds());
        } else {
            self.invalidate_chosen();
            let changed = self.history.undo(&mut self.image);
            self.after_history(changed);
        }
    }

    fn redo(&mut self) {
        self.invalidate_chosen();
        let changed = self.history.redo(&mut self.image);
        self.after_history(changed);
    }

    /// The chosen mark may have moved or gone.
    fn after_history(&mut self, changed: Rect) {
        if self.chosen.is_some_and(|id| self.history.bounds_of(id).is_empty()) {
            self.chosen = None;
        }
        self.invalidate_chosen();
        self.repaint(changed);
        self.update_over_delete();
    }

    // ---- marks that were drawn before

    /// The topmost mark at a point of the selection.
    fn mark_at(&self, p: Point) -> Option<MarkId> {
        if self.setup.is_some() || !self.selection.rect().contains(p) {
            return None;
        }
        self.history.mark_at(p, scaled(4.0, self.scale) as f32)
    }

    fn choose(&mut self, id: Option<MarkId>) {
        if id != self.chosen {
            self.invalidate_chosen();
            self.chosen = id;
            self.invalidate_chosen();
            self.update_over_delete();
        }
    }

    /// The frame around the chosen mark, and its button to delete it at the top right corner, inside the picture.
    fn chosen_parts(&self) -> Option<(Rect, Rect)> {
        let bounds = self.history.bounds_of(self.chosen?);
        if bounds.is_empty() {
            return None;
        }
        let frame = bounds.inflate(scaled(3.0, self.scale));
        let (size, image) = (scaled(18.0, self.scale), self.image.bounds());
        let button = Rect::from_size(frame.r - size / 2, frame.t - size / 2, size, size);
        let button =
            button.offset((image.r - button.r).min(0).max(image.l - button.l), (image.b - button.b).min(0).max(image.t - button.t));
        Some((frame, button))
    }

    fn delete_button(&self) -> Option<Rect> {
        self.chosen_parts().map(|(_, button)| button)
    }

    fn invalidate_chosen(&mut self) {
        if let Some((frame, button)) = self.chosen_parts() {
            self.invalidate_outline(frame, painter::mark_frame_width(self.scale));
            self.invalidate(button);
        }
    }

    fn update_over_delete(&mut self) {
        let over = !self.is_busy() && self.delete_button().is_some_and(|r| r.contains(self.mouse));
        if over != self.over_delete {
            self.over_delete = over;
            if let Some(button) = self.delete_button() {
                self.invalidate(button);
            }
            self.update_tip();
        }
    }

    fn delete_chosen(&mut self) {
        if let Some(id) = self.chosen {
            self.invalidate_chosen();
            self.chosen = None;
            let changed = self.history.delete(&mut self.image, id);
            self.repaint(changed);
            self.update_over_delete();
        }
    }

    /// Repaints where the mark was and where it is, with its frame if it is chosen.
    fn move_mark(&mut self, id: MarkId, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        self.invalidate_chosen();
        for changed in self.history.move_by(&mut self.image, id, dx, dy) {
            self.invalidate(changed);
        }
        self.invalidate_chosen();
    }

    /// By a pixel, or by ten with Shift; never out of the selection, where it could not be clicked again.
    fn nudge_chosen(&mut self, key: Key, far: bool) {
        let Some(id) = self.chosen else { return };
        let step = if far { 10 } else { 1 };
        let (dx, dy) = match key {
            Key::Left => (-step, 0),
            Key::Right => (step, 0),
            Key::Up => (0, -step),
            _ => (0, step),
        };
        if self.history.bounds_of(id).offset(dx, dy).intersects(self.selection.rect()) {
            self.move_mark(id, dx, dy);
            self.history.moved(id, dx, dy, true);
            self.repaint(Rect::default());
            self.update_over_delete();
        }
    }

    fn repaint(&mut self, area: Rect) {
        self.invalidate(area);
        self.invalidate_button(Some(ButtonId::Undo));
        self.invalidate_button(Some(ButtonId::Redo));
    }

    /// The first press selects the monitor under the mouse, the second all monitors.
    fn select_all(&mut self) {
        self.commit_text();
        let monitor = self.monitor_with_mouse().bounds;
        let all = if self.selection.rect() == monitor { self.image.bounds() } else { monitor };
        self.change_selection(|s| s.set(all));
    }

    fn select_window(&mut self) {
        let window = self.window;
        if !window.bounds.is_empty() {
            self.change_selection(|s| s.set(window.bounds));
            self.find_corners(window, window.bounds);
        }
    }

    fn select_last(&mut self) {
        let last = self.last;
        if !last.is_empty() {
            self.change_selection(|s| s.set(last));
        }
    }

    fn select_monitor(&mut self, taskbar: bool) {
        let monitor = self.monitor_with_mouse();
        self.change_selection(|s| s.set(if taskbar { monitor.bounds } else { monitor.work }));
    }

    fn move_selection(&mut self, key: Key, resize: bool) {
        let (dx, dy) = match key {
            Key::Left => (-1, 0),
            Key::Right => (1, 0),
            Key::Up => (0, -1),
            _ => (0, 1),
        };
        if self.selection.exists() {
            self.change_selection(|s| if resize { s.grow(dx, dy) } else { s.nudge(dx, dy) });
        }
    }

    fn pick_from_palette(&mut self, p: Point) {
        let Some(palette) = &self.palette else { return };
        if let Some(i) = palette.color_cells.iter().position(|c| c.contains(p)) {
            let color = COLORS[i];
            if self.tool == Some(ButtonId::Marker) {
                self.style.marker_color = color;
            } else {
                self.style.color = color;
            }
            self.invalidate_button(Some(ButtonId::Color));
            self.edit_text(|t| t.color = color);
            self.close_popup();
        } else if let Some(i) = palette.width_cells.iter().position(|c| c.contains(p)) {
            self.set_width(WIDTHS[i]);
        }
    }

    fn set_width(&mut self, width: i32) {
        let width = width.clamp(MIN_WIDTH, MAX_WIDTH);
        if width == self.style.width {
            return;
        }
        self.style.width = width;
        let size = self.text_size();
        self.edit_text(|t| t.size = size);
        if let Some(palette) = &self.palette {
            self.invalidate(palette.panel);
        }
        self.update_label();
    }

    fn toggle_palette(&mut self) {
        let was_open = self.palette.is_some();
        self.close_popup();
        if was_open {
            return;
        }
        self.set_tip(Label::default());
        if let Some(ui) = &self.toolbar {
            let palette = Palette::new(ui.rect_of(ButtonId::Color), ui.panel, self.monitor, self.scale);
            self.invalidate_panel(palette.panel, self.scale);
            self.palette = Some(palette);
        }
    }

    fn toggle_flyout(&mut self, more: ButtonId) {
        let was_open = self.flyout.as_ref().is_some_and(|x| x.more == more);
        self.close_popup();
        if was_open {
            return;
        }
        self.set_tip(Label::default());
        if let Some(ui) = &self.toolbar {
            let list = Flyout::new(more, ui, self.monitor);
            self.invalidate_panel(list.panel, self.scale);
            self.flyout = Some(list);
        }
    }

    /// Of the palette or the list of tools. Never are both open.
    fn popup_panel(&self) -> Option<Rect> {
        self.palette.as_ref().map(|x| x.panel).or(self.flyout.as_ref().map(|x| x.panel))
    }

    fn close_popup(&mut self) {
        if let Some(panel) = self.popup_panel() {
            (self.palette, self.flyout) = (None, None);
            self.invalidate_panel(panel, self.scale);
        }
    }

    // ---- selection and layout

    fn zone_at(&self, p: Point) -> HitZone {
        self.selection.hit_test(p, scaled(8.0, self.scale), scaled(if self.tool.is_none() { 6.0 } else { 2.0 }, self.scale))
    }

    fn monitor_with_mouse(&self) -> Monitor {
        monitor_at(&self.monitors, Rect::at(self.mouse))
    }

    fn follow_monitor_of(&mut self, area: Rect) {
        let m = monitor_at(&self.monitors, area);
        (self.monitor, self.scale) = (m.bounds, m.scale);
    }

    /// Changes the selection and repaints only what differs, so dragging a huge selection stays smooth.
    fn change_selection(&mut self, change: impl FnOnce(&mut Selection)) {
        let before = self.selection.rect();
        let had_bar = self.bar_panel().is_some();
        change(&mut self.selection);
        let after = self.selection.rect();
        if before != after {
            self.choose(None);
            self.invalidate_frame(before);
        }
        if before != after || self.selection.is_dragging() {
            self.remove_bars();
        }
        // After what goes and before what comes, because all of it follows the scale of the monitor it is on.
        if self.selection.exists() {
            self.follow_monitor_of(after);
        }
        if before != after {
            self.invalidate_frame(after);
            before.except(after).chain(after.except(before)).for_each(|r| self.invalidate(r));
        }
        if let Some(stamp) = &mut self.stamp {
            let was = stamp.rect();
            stamp.fit(after, self.scale);
            let is = stamp.rect();
            if was != is {
                self.invalidate_in_selection(was);
                self.invalidate(is);
            }
        }
        let was = self.watermark.area();
        let area = if self.selection.is_dragging() { Rect::default() } else { after };
        if self.watermark.fit(area, self.scale) {
            self.invalidate_in_selection(was);
            self.invalidate(area);
        }
        if before != after || had_bar == self.selection.is_dragging() {
            self.lay_out_bars();
        }
        self.update_start();
        self.update_label();
        self.update_aim();
    }

    /// While nothing is selected, shows the start bar and highlights what a click would select.
    fn update_start(&mut self) {
        self.update_start_bar();
        // While the button is down the target stays, even if a wobbly click ends just outside it.
        if self.selection.is_dragging() && !self.selection.exists() {
            return;
        }
        let free = !self.selection.exists() && !self.is_on_bar(self.mouse);
        let window = self.windows.iter().find(|w| free && w.bounds.contains(self.mouse)).copied().unwrap_or_default();
        if window != self.window {
            self.window = window;
            self.regions = vec![window.bounds];
            self.zoom = 0;
            self.set_target(window.bounds);
        }
        // The answer comes later; until then the current target stays.
        if window != AppWindow::default() {
            self.requests.retain(|r| !matches!(r, Request::FindRegions(..)));
            self.requests.push(Request::FindRegions(window, self.mouse));
        }
    }

    /// The regions of a window at the mouse, from outside to inside.
    pub fn regions_found(&mut self, window: isize, found: &[Rect]) {
        if window != self.window.handle || self.is_busy() {
            return;
        }
        let mut regions = vec![self.window.bounds];
        // Many layers are only a few pixels smaller than the one around them. Those would make the wheel seem stuck.
        let step = scaled(8.0, self.scale);
        for &r in found {
            let around = regions[regions.len() - 1];
            if around.width() - r.width() >= step || around.height() - r.height() >= step {
                regions.push(r);
            }
        }
        self.regions = regions;

        // A larger region that the user asked for is kept for as long as the mouse is inside it.
        if self.zoom < 0 && self.regions.contains(&self.target) {
            return;
        }
        self.zoom = self.zoom.max(0);
        self.set_target(self.regions[(self.suggested_region() + self.zoom as usize).min(self.regions.len() - 1)]);
    }

    /// The smallest region that is more than a button or a line of text.
    fn suggested_region(&self) -> usize {
        let large = |r: &Rect| r.width() as f32 >= 160.0 * self.scale && r.height() as f32 >= 100.0 * self.scale;
        self.regions.iter().rposition(large).unwrap_or(0)
    }

    fn zoom_region(&mut self, steps: i32) {
        let Some(current) = self.regions.iter().position(|r| *r == self.target && !r.is_empty()) else { return };
        let next = (current as i32 - steps).clamp(0, self.regions.len() as i32 - 1);
        self.zoom = next - self.suggested_region() as i32;
        self.set_target(self.regions[next as usize]);
    }

    fn set_target(&mut self, next: Rect) {
        if next == self.target {
            return;
        }
        self.invalidate(self.target);
        self.target = next;
        self.invalidate(next);
        if !next.is_empty() {
            self.follow_monitor_of(next);
        }
        self.update_label();
    }

    fn update_start_bar(&mut self) {
        let wanted = !self.selection.exists();
        let fits = match &self.start {
            Some(bar) => wanted && bar.monitor.contains(self.mouse),
            None => !wanted,
        };
        if fits {
            return;
        }
        if let Some(bar) = self.start.take() {
            self.invalidate_panel(bar.panel, bar.scale);
        }
        if wanted {
            let m = self.monitor_with_mouse();
            let bar = StartBar::new(m.bounds, m.scale, self.setup.is_some(), !self.windows.is_empty(), !self.last.is_empty());
            self.invalidate_panel(bar.panel, bar.scale);
            self.start = Some(bar);
        }
    }

    /// Before there is a selection, and while its edges are being dragged. Moving the whole selection needs no aim.
    fn aim(&self) -> Option<Aim> {
        if !self.image.bounds().contains(self.mouse) {
            return None;
        }
        if self.selection.exists() {
            return self.selection.is_shaping().then_some(Aim { monitor: self.monitor, scale: self.scale, is_choosing: false });
        }
        let bar = self.start.as_ref().filter(|_| !self.is_on_bar(self.mouse))?;
        Some(Aim { monitor: bar.monitor, scale: bar.scale, is_choosing: true })
    }

    /// Shows the enlarged pixels and the lines through the mouse where the user has to aim.
    fn update_aim(&mut self) {
        let mouse = self.mouse;
        if self.copied_at != Some(mouse) {
            self.copied_at = None;
        }
        let aim = self.aim();
        let lens = match &aim {
            Some(aim) if self.magnify => {
                let hint = aim.is_choosing && self.setup.is_none();
                let copied = aim.is_choosing && self.copied_at.is_some();
                // Before the first point the area is usually dragged down and to the right; after it, the selection is there.
                let avoid = if aim.is_choosing {
                    Rect { l: mouse.x, t: mouse.y, ..aim.monitor }
                } else {
                    self.selection.rect().inflate(painter::frame_reach(aim.scale))
                };
                // Only a drag keeps it where it is. Before that it would stay below for good once the mouse was near the top.
                let was = (!aim.is_choosing && !self.lens.rect.is_empty()).then_some(self.lens.quadrant);
                let (rect, quadrant) = magnifier::place(mouse, aim.monitor, aim.scale, hint, avoid, was);
                Lens { rect, at: mouse, scale: aim.scale, hint, copied, quadrant }
            }
            _ => Lens::default(),
        };
        if lens != self.lens {
            self.invalidate_panel(self.lens.rect, self.lens.scale);
            self.lens = lens;
            self.invalidate_panel(lens.rect, lens.scale);
        }
        let crosshair = aim.map_or(Crosshair::default(), |_| {
            // On the monitor with the mouse, which may be another one than that of the selection.
            let Monitor { bounds, scale, .. } = self.monitor_with_mouse();
            Crosshair { at: mouse, monitor: bounds, scale }
        });
        if crosshair != self.crosshair {
            let was = std::mem::replace(&mut self.crosshair, crosshair);
            was.parts().chain(crosshair.parts()).for_each(|part| self.invalidate(part));
        }
    }

    fn remove_bars(&mut self) {
        if let Some(ui) = self.toolbar.take() {
            self.invalidate_panel(ui.panel, ui.scale);
        }
        if let Some(bar) = self.record_bar.take() {
            self.invalidate_panel(bar.panel, bar.scale);
        }
        self.close_popup();
        self.set_hover(None);
    }

    fn lay_out_bars(&mut self) {
        self.remove_bars();
        if !self.selection.exists() || self.selection.is_dragging() {
            return;
        }
        let (selection, scale) = (self.selection.rect(), self.scale);
        let panel = if self.setup.is_some() {
            // Not over the taskbar, where the bar shown while recording cannot be: the buttons are to stay in place.
            let work = monitor_at(&self.monitors, selection).work;
            self.record_bar.insert(RecordBar::new(selection, work, scale, self.clicks_unknown)).panel
        } else {
            self.toolbar.insert(Toolbar::new(selection, self.monitor, scale, self.style.tools, self.scrolls)).panel
        };
        self.invalidate_panel(panel, scale);
    }

    fn update_label(&mut self) {
        let sel = if self.selection.exists() { self.selection.rect() } else { self.target };
        let mut next = Label::default();
        if !sel.is_empty() {
            next.text = format!("{} × {}", sel.width(), sel.height());
            if self.tool.is_some() {
                next.text += "   ";
                next.text += &strings::line_width(self.style.width);
            }
            let r = painter::label_rect(&next.text, sel.l, 0, self.scale);
            let gap = scaled(8.0, self.scale);
            let above = r.offset((self.monitor.r - r.r).min(0).max(self.monitor.l - r.l), sel.t - gap - r.height());
            // Inside at the top when there is no room above, or the toolbar is there.
            let taken = above.t < self.monitor.t || self.bar_panel().is_some_and(|bar| bar.intersects(above));
            next.rect = if taken { above.offset(gap, 2 * gap + r.height()) } else { above };
        }
        if next != self.label {
            self.invalidate(self.label.rect);
            self.invalidate(next.rect);
            self.label = next;
        }
    }

    fn set_hover(&mut self, id: Option<ButtonId>) {
        if id != self.hover {
            self.invalidate_button(self.hover);
            self.hover = id;
            self.invalidate_button(id);
            self.update_tip();
        }
    }

    /// Says what the button under the mouse does. The buttons of the start bar do so themselves.
    fn update_tip(&mut self) {
        let mut tip = Label::default();
        if let (Some(id), Some(bar), None) = (self.hover, self.bar_panel(), self.popup_panel()) {
            tip.text = self.tip_for(id);
            tip.rect = painter::tip_rect(&tip.text, buttons::rect_of(self.buttons(), id), bar, self.monitor, self.scale);
        } else if let Some(button) = self.delete_button().filter(|_| self.over_delete) {
            tip.text = strings::delete_mark().into();
            tip.rect = painter::tip_rect(&tip.text, button, button, self.monitor, self.scale);
        }
        self.set_tip(tip);
    }

    fn set_tip(&mut self, tip: Label) {
        if tip != self.tip {
            self.invalidate(self.tip.rect);
            self.invalidate(tip.rect);
            self.tip = tip;
        }
    }

    fn tip_for(&self, id: ButtonId) -> String {
        let text = match id {
            ButtonId::Color => strings::color_and_width(),
            ButtonId::Undo => strings::undo(),
            ButtonId::Redo => strings::redo(),
            ButtonId::Scroll => strings::scroll_capture(),
            ButtonId::Pin => strings::pin(),
            ButtonId::Copy => strings::copy(),
            ButtonId::Save => strings::save(),
            ButtonId::Close => strings::close(),
            ButtonId::Record => strings::record_tip(),
            ButtonId::MorePens | ButtonId::MoreForms | ButtonId::MoreMarks => strings::more_tools(),
            _ => match self.setup {
                Some(setup) => return record_bar::tip_of(id, setup),
                None => flyout::text_of(id),
            },
        };
        text.into()
    }

    /// The start bar, the toolbar and the record bar are never shown together.
    fn buttons(&self) -> &[Button] {
        match (&self.start, &self.toolbar, &self.record_bar) {
            (Some(bar), ..) => &bar.buttons,
            (_, Some(ui), _) => &ui.buttons,
            (.., Some(bar)) => &bar.buttons,
            _ => &[],
        }
    }

    fn button_at(&self, p: Point) -> Option<ButtonId> {
        buttons::hit_test(self.buttons(), p)
    }

    fn is_on_bar(&self, p: Point) -> bool {
        self.start.as_ref().is_some_and(|bar| bar.panel.contains(p)) || self.bar_panel().is_some_and(|bar| bar.contains(p))
    }

    /// Of the bar at the selection.
    fn bar_panel(&self) -> Option<Rect> {
        self.toolbar.as_ref().map(|ui| ui.panel).or(self.record_bar.as_ref().map(|bar| bar.panel))
    }

    // ---- repainting

    fn invalidate(&mut self, area: Rect) {
        if !area.is_empty() {
            self.dirty.push(area);
        }
    }

    /// A panel with its shadow.
    fn invalidate_panel(&mut self, panel: Rect, scale: f32) {
        if !panel.is_empty() {
            self.invalidate(panel.inflate(bar::reach(scale)));
        }
    }

    fn invalidate_button(&mut self, id: Option<ButtonId>) {
        if let Some(id) = id {
            self.invalidate(buttons::rect_of(self.buttons(), id));
        }
    }

    fn invalidate_in_selection(&mut self, area: Rect) {
        self.invalidate(area.intersect(self.selection.rect()));
    }

    fn invalidate_frame(&mut self, sel: Rect) {
        let d = painter::frame_reach(self.scale);
        self.invalidate_outline(sel.inflate(d), 2 * d);
    }

    /// The four sides of a rectangle, as far in as given.
    fn invalidate_outline(&mut self, r: Rect, width: i32) {
        if r.is_empty() {
            return;
        }
        self.invalidate(Rect { b: r.t + width, ..r });
        self.invalidate(Rect { t: r.b - width, ..r });
        self.invalidate(Rect { r: r.l + width, ..r });
        self.invalidate(Rect { l: r.r - width, ..r });
    }

    /// Paints everything visible inside the surface's area.
    pub fn paint(&self, s: &mut Surface) {
        s.copy_dimmed_from(&self.image);
        if !self.target.is_empty() {
            s.clip(self.target).copy_from(&self.image);
            painter::target(s, self.target, self.scale);
            painter::label(s, &self.label.text, self.label.rect, self.scale);
        }
        if self.screens.is_some() {
            return painter::notice(s, &self.tip.text, self.tip.rect, self.scale);
        }
        self.crosshair.paint_lines(s); // below the selection, which has a frame of its own
        if let Some(bar) = &self.start {
            painter::start(s, bar, self.hover);
        }
        if self.selection.exists() {
            self.paint_selection(s);
        }
        self.crosshair.paint_plus(s);
        if let Some(brush) = &self.brush {
            brush.paint(s);
        }
        let lens = &self.lens;
        if !lens.rect.is_empty() {
            let hint = if lens.copied { strings::color_copied() } else { strings::copy_color_hint() };
            magnifier::paint(s, lens.rect, &self.image, lens.at, lens.scale, lens.hint.then_some(hint));
        }
    }

    fn paint_selection(&self, s: &mut Surface) {
        let (sel, scale) = (self.selection.rect(), self.scale);
        let mut inside = s.clip(sel);
        if !inside.area().is_empty() {
            inside.copy_from(&self.image);
            if let Some(shape) = &self.drawing {
                shape.draw(&mut inside, Some(&self.image));
            }
            if let Some(typing) = &self.typing {
                typing.draw(&mut inside);
            }
            self.watermark.draw(&mut inside);
            if let Some(stamp) = &self.stamp {
                stamp.draw(&mut inside);
            }
        }
        painter::frame(s, sel, self.image.bounds(), scale);
        if let Some((frame, button)) = self.chosen_parts() {
            painter::mark_frame(s, frame, scale);
            painter::delete_button(s, button, self.over_delete, scale);
        }
        painter::label(s, &self.label.text, self.label.rect, scale);
        if let Some(ui) = &self.toolbar {
            let state = ToolbarState {
                active: self.tool,
                hover: self.hover,
                color: self.tool_color(),
                can_undo: self.history.can_undo(),
                can_redo: self.history.can_redo(),
            };
            painter::toolbar(s, ui, &state);
        }
        if let (Some(bar), Some(setup)) = (&self.record_bar, self.setup) {
            painter::record_bar(s, bar, setup, self.hover);
        }
        if let Some(palette) = &self.palette {
            painter::palette(s, palette, self.tool_color(), self.style.width, self.mouse, scale);
        }
        if let Some(list) = &self.flyout {
            painter::flyout(s, list, self.tool, self.mouse, scale);
        }
        painter::label(s, &self.tip.text, self.tip.rect, scale);
    }
}

#[cfg(test)]
mod tests;
