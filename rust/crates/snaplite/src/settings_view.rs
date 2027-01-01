//! The settings and the start window on systems without controls of their own for all programs: how they look, and what mouse and
//! keyboard do in them. It is told what the user does; whoever owns the window then does what it asks for.

use std::fs;
#[cfg(target_os = "macos")]
use std::ops::Range;
use std::path::{Path, PathBuf};

use snaplite_core::app::hotkey::{Hotkey, Modifiers};
use snaplite_core::app::settings::ImageFormat;
use snaplite_core::app::theme::{Palette, ThemeChoice};
use snaplite_core::canvas::{Align, Canvas};
use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::icons;
use snaplite_core::input::{Cursor, Key};
use snaplite_core::pixels::{Bitmap, Premultiplied, Surface};
use snaplite_core::recording::setup::{COUNTDOWNS, RecordingSetup};
use snaplite_core::scaling::Scaler;
use snaplite_core::stamp::StampPlace;
use snaplite_core::strings::{self, Language};
use snaplite_core::text::{self, Font};
use snaplite_core::watermark;

use crate::settings_layout::{ABOUT_ICON, Control, Desktop, Keys, Kind, Layout, NAV_WIDTH, Page, Permission, START_ICON, Shortened, id};
use crate::state::settings;

/// What the owner of the window has to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Close,
    /// The settings were changed: apply the theme, start with the system or not if that is given, save, and close the window.
    Save(Option<bool>),
    /// One thing was changed at once, in the start window.
    SaveNow,
    Autostart(bool),
    /// Enter the shortcuts in the list of the desktop, or take them out.
    ListKeys(bool),
    /// Put a shortcut to SnapLite on the desktop, or take it away.
    Shortcut(bool),
    /// Have the system ask the user.
    Allow(Permission),
    /// Shown at once, but not saved.
    Theme(ThemeChoice),
    /// All texts changed.
    Language,
    /// Have the user choose a folder, and call [`View::folder_chosen`].
    Browse(i32, PathBuf),
    OpenWeb(String),
    /// The button for a newer version was clicked.
    Update,
    Warn(String),
    /// Whether a box waits for any shortcut now, so that none may do anything.
    RecordShortcut(bool),
    TryCapture,
    OpenSettings(Page),
    /// The program in its folder.
    ShowProgram,
    /// Call [`View::insert`] with the text on the clipboard.
    Paste,
    Copy(String),
}

/// A key as the view needs it.
#[derive(Clone, Copy, Debug)]
pub struct Pressed {
    pub key: Option<Key>,
    pub modifiers: Modifiers,
    pub is_tab: bool,
    pub is_repeated: bool,
    /// What it types.
    pub text: Option<char>,
}

/// A text that the user can change.
#[derive(Clone, Default)]
struct Edit {
    text: String,
    /// In bytes.
    caret: usize,
    /// Whether all of it is marked, so that typing replaces it.
    is_marked: bool,
    /// How many bytes before the caret an input method is still working on, and may replace.
    draft: usize,
}

impl Edit {
    fn new(text: &str) -> Self {
        Self { text: text.to_owned(), caret: text.len(), is_marked: false, draft: 0 }
    }

    fn insert(&mut self, text: &str) {
        self.compose(text);
        self.draft = 0;
    }

    /// Puts what an input method has made of the keys so far in the place of what it had made before.
    fn compose(&mut self, text: &str) {
        if text.is_empty() && self.draft == 0 {
            return;
        }
        self.delete_marked();
        let start = self.caret - self.draft;
        self.text.replace_range(start..self.caret, text);
        (self.caret, self.draft) = (start + text.len(), text.len());
    }

    fn delete_marked(&mut self) -> bool {
        if self.is_marked {
            *self = Self::default();
            return true;
        }
        false
    }

    fn before(&self) -> usize {
        self.text[..self.caret].char_indices().next_back().map_or(0, |c| c.0)
    }

    fn after(&self) -> usize {
        self.text[self.caret..].chars().next().map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    /// Returns false when the key means nothing in a text.
    fn key(&mut self, key: Key) -> bool {
        match key {
            Key::Backspace => {
                if !self.delete_marked() {
                    let from = self.before();
                    self.text.drain(from..self.caret);
                    self.caret = from;
                }
            }
            Key::Delete => {
                if !self.delete_marked() {
                    self.text.drain(self.caret..self.after());
                }
            }
            Key::Left => self.caret = if self.is_marked { 0 } else { self.before() },
            Key::Right => self.caret = if self.is_marked { self.text.len() } else { self.after() },
            Key::Home => self.caret = 0,
            Key::End => self.caret = self.text.len(),
            _ => return false,
        }
        self.is_marked = false;
        true
    }

    /// The same for a part of the text, from and to a byte, as an input method of macOS wants it.
    #[cfg(target_os = "macos")]
    fn replace(&mut self, part: Range<usize>, text: &str, is_draft: bool) {
        let start = if self.delete_marked() { 0 } else { part.start };
        self.text.replace_range(start..part.end.min(self.text.len()).max(start), text);
        (self.caret, self.draft) = (start + text.len(), if is_draft { text.len() } else { 0 });
    }

    /// How far the text is moved to the left, so that the caret is seen.
    fn shift(&self, room: i32, font: Font) -> i32 {
        (text::width(&self.text[..self.caret], font) + 2 - room).max(0)
    }

    fn put_caret(&mut self, x: i32, room: i32, font: Font) {
        let x = x + self.shift(room, font);
        let ends = self.text.char_indices().map(|c| c.0).chain([self.text.len()]);
        self.caret = ends.min_by_key(|&end| (text::width(&self.text[..end], font) - x).abs()).unwrap_or(0);
        self.is_marked = false;
    }
}

pub struct View {
    layout: Layout,
    /// Whether it looks different from when it was painted last.
    is_dirty: bool,
    page: Page,
    scale: f32,
    /// By the number of its box.
    edits: Vec<(i32, Edit)>,
    hotkeys: Vec<(i32, Hotkey)>,
    /// These three are places in the list of controls.
    focus: Option<usize>,
    hover: Option<usize>,
    pressed: Option<usize>,
    /// Only once the keyboard is used.
    shows_focus: bool,
    caret_visible: bool,
    autostart: bool,
    /// The setup for recordings that the window opened with.
    shown_setup: RecordingSetup,
    shown_theme: ThemeChoice,
    desktop: Desktop,
    /// Where this program is, for the start window.
    program: String,
    requests: Vec<Request>,
}

impl View {
    pub fn settings(page: Page, scale: f32, autostart: bool, desktop: Desktop) -> Self {
        Self::new(page, scale, autostart, desktop, Path::new(""))
    }

    pub fn start(scale: f32, autostart: bool, desktop: Desktop, program: &Path) -> Self {
        Self::new(Page::Start, scale, autostart, desktop, program)
    }

    fn new(page: Page, scale: f32, autostart: bool, desktop: Desktop, program: &Path) -> Self {
        let program = program.to_string_lossy().into_owned();
        let mut new = Self {
            layout: layout_of(page, autostart, &desktop, &program),
            is_dirty: true,
            page,
            scale,
            edits: Vec::new(),
            hotkeys: Vec::new(),
            focus: None,
            hover: None,
            pressed: None,
            shows_focus: false,
            caret_visible: true,
            autostart,
            shown_setup: settings(|s| s.recording),
            shown_theme: settings(|s| s.theme),
            desktop,
            program,
            requests: Vec::new(),
        };
        for c in &new.layout.controls {
            match c.kind {
                Kind::Field => new.edits.push((c.id, Edit::new(&c.text))),
                Kind::Shortcut => new.hotkeys.push((c.id, Hotkey::parse(&c.text).unwrap_or_default())),
                _ => {}
            }
        }
        new.focus = new.find(if new.is_start() { id::OK } else { id::NAV + page as i32 });
        new
    }

    /// In the language of now. What was entered stays.
    pub fn rebuild(&mut self) {
        self.is_dirty = true;
        let on: Vec<(i32, bool)> = self.layout.controls.iter().filter(|c| c.id != 0).map(|c| (c.id, c.on)).collect();
        let focused = self.focus.map(|i| self.layout.controls[i].id);
        self.layout = layout_of(self.page, self.autostart, &self.desktop, &self.program);
        for control in &mut self.layout.controls {
            if let Some(before) = on.iter().find(|b| b.0 == control.id) {
                control.on = before.1;
            }
        }
        (self.hover, self.pressed) = (None, None);
        self.focus = focused.and_then(|id| self.find(id));
    }

    pub fn show_desktop(&mut self, desktop: Desktop) {
        self.desktop = desktop;
        self.rebuild();
    }

    pub fn is_start(&self) -> bool {
        self.page == Page::Start
    }

    pub fn show_page(&mut self, page: Page) {
        self.page = page;
        self.hover = None;
        self.is_dirty = true;
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.is_dirty)
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    fn px(&self, length: i32) -> i32 {
        scaled(length as f32, self.scale)
    }

    fn px_rect(&self, r: Rect) -> Rect {
        Rect::new(self.px(r.l), self.px(r.t), self.px(r.r), self.px(r.b))
    }

    /// Where the middle of a control is.
    #[cfg(test)]
    pub fn middle_of(&self, id: i32) -> Point {
        let r = self.px_rect(self.layout.controls[self.find(id).unwrap()].rect);
        Point::new((r.l + r.r) / 2, (r.t + r.b) / 2)
    }

    pub fn size(&self) -> (i32, i32) {
        (self.px(self.layout.width), self.px(self.layout.height))
    }

    // ---- what is where

    fn find(&self, id: i32) -> Option<usize> {
        self.layout.controls.iter().position(|c| c.id == id)
    }

    fn is_shown(&self, control: &Control) -> bool {
        control.page.is_none_or(|page| page == self.page)
    }

    /// A GIF has no sound and a frame rate of its own.
    fn is_enabled(&self, control: &Control) -> bool {
        const VIDEO_ONLY: [i32; 5] = [id::FPS_30, id::FPS_60, id::SYSTEM_SOUND, id::MICROPHONE, id::CLICK_SOUND];
        !(VIDEO_ONLY.contains(&control.id) && self.is_on(id::GIF))
    }

    fn is_used(&self, control: &Control) -> bool {
        let does_something = !matches!(control.kind, Kind::Header | Kind::Label | Kind::Hint | Kind::Title | Kind::Paragraph | Kind::Key);
        does_something && self.is_shown(control) && self.is_enabled(control)
    }

    fn at(&self, p: Point) -> Option<usize> {
        self.layout.controls.iter().position(|c| self.is_used(c) && self.px_rect(c.rect).contains(p))
    }

    fn is_on(&self, id: i32) -> bool {
        self.find(id).is_some_and(|i| self.layout.controls[i].on)
    }

    /// The first of several choices that is on, whose numbers follow each other.
    fn chosen<T: Copy>(&self, first: i32, choices: &[T]) -> T {
        let on = (first..).zip(choices).find(|&(id, _)| self.is_on(id));
        *on.map_or(&choices[0], |(_, choice)| choice)
    }

    fn focused(&self) -> Option<&Control> {
        self.focus.map(|i| &self.layout.controls[i])
    }

    fn edit(&mut self) -> Option<&mut Edit> {
        let id = self.focused().filter(|c| c.kind == Kind::Field)?.id;
        self.edits.iter_mut().find(|e| e.0 == id).map(|e| &mut e.1)
    }

    pub fn is_typing(&self) -> bool {
        self.focused().is_some_and(|c| c.kind == Kind::Field)
    }

    pub fn is_recording_shortcut(&self) -> bool {
        self.focused().is_some_and(|c| c.kind == Kind::Shortcut)
    }

    pub fn blink_caret(&mut self) {
        self.is_dirty = true;
        self.caret_visible = !self.caret_visible;
    }

    fn set_focus(&mut self, to: Option<usize>) {
        let before = self.is_recording_shortcut();
        self.focus = to;
        self.caret_visible = true;
        self.edits.iter_mut().for_each(|e| (e.1.is_marked, e.1.draft) = (false, 0));
        if self.is_recording_shortcut() != before {
            self.requests.push(Request::RecordShortcut(!before));
        }
    }

    // ---- mouse

    pub fn cursor(&self) -> Cursor {
        let is_field = self.hover.is_some_and(|i| self.layout.controls[i].kind == Kind::Field);
        if is_field { Cursor::Text } else { Cursor::Arrow }
    }

    pub fn mouse_move(&mut self, p: Point) {
        let new = self.at(p);
        self.is_dirty |= std::mem::replace(&mut self.hover, new) != new;
    }

    pub fn mouse_left(&mut self) {
        self.is_dirty |= self.hover.take().is_some();
    }

    pub fn mouse_down(&mut self, p: Point) {
        self.is_dirty = true;
        self.shows_focus = false;
        self.pressed = self.at(p);
        let Some(at) = self.pressed else { return };
        self.set_focus(Some(at));
        let (area, inset, font) = (self.px_rect(self.layout.controls[at].rect), self.px(9), plain(self.px(14)));
        if let Some(edit) = self.edit() {
            edit.put_caret(p.x - area.l - inset, area.width() - 2 * inset, font);
        }
    }

    pub fn mouse_up(&mut self, p: Point) {
        self.is_dirty = true;
        let pressed = self.pressed.take();
        if let Some(at) = self.at(p).filter(|&at| Some(at) == pressed) {
            self.press(at);
        }
    }

    // ---- keyboard

    pub fn key_down(&mut self, pressed: Pressed) {
        let Pressed { key, modifiers, .. } = pressed;
        (self.caret_visible, self.is_dirty) = (true, true);
        if pressed.is_tab {
            self.shows_focus = true;
            return self.move_focus(if modifiers.shift { -1 } else { 1 });
        }
        match key {
            Some(Key::Escape) => return self.command(id::CANCEL),
            Some(Key::Enter) => {
                // One that is still held down, from opening the program or from a button here, is no answer.
                if !pressed.is_repeated {
                    let is_button = |c: &Control| matches!(c.kind, Kind::Button | Kind::Primary);
                    let at = self.focused().filter(|c| is_button(c)).map(|c| c.id).unwrap_or(id::OK);
                    self.command(at);
                }
                return;
            }
            _ => {}
        }
        if self.is_recording_shortcut() {
            return self.record(key, modifiers);
        }
        if self.is_typing() {
            return self.type_key(pressed);
        }
        let step = match key {
            Some(Key::Down | Key::Right) => 1,
            Some(Key::Up | Key::Left) => -1,
            Some(Key::Space) if !pressed.is_repeated => {
                self.shows_focus = true;
                if let Some(at) = self.focus {
                    self.press(at);
                }
                return;
            }
            _ => return,
        };
        self.shows_focus = true;
        self.move_choice(step);
    }

    fn type_key(&mut self, pressed: Pressed) {
        let is_number = self.focused().is_some_and(|c| c.id == id::QUALITY);
        let mut requests = Vec::new();
        let Some(edit) = self.edit() else { return };
        edit.draft = 0;
        match (pressed.modifiers.is_command(), pressed.key) {
            (true, Some(Key::Char('A'))) => edit.is_marked = !edit.text.is_empty(),
            (true, Some(Key::Char(c @ ('C' | 'X')))) if !edit.text.is_empty() => {
                requests.push(Request::Copy(edit.text.clone()));
                if c == 'X' {
                    *edit = Edit::default();
                }
            }
            (true, Some(Key::Char('V'))) => requests.push(Request::Paste),
            (_, Some(key)) if edit.key(key) => {}
            _ => {
                if let Some(c) = pressed.text.filter(|c| !is_number || c.is_ascii_digit()) {
                    edit.insert(c.encode_utf8(&mut [0; 4]));
                }
            }
        }
        self.requests.extend(requests);
    }

    /// What an input method has made of the keys so far, or nothing when it is done; then the text comes with [`Self::insert`].
    #[cfg(any(target_os = "linux", test))]
    pub fn compose(&mut self, text: &str) {
        self.is_dirty = true;
        if let Some(edit) = self.edit() {
            edit.compose(text);
        }
    }

    /// Whether some of a text may still be replaced by the input method. Else it has to forget what it was working on.
    pub fn is_composing(&self) -> bool {
        self.edits.iter().any(|e| e.1.draft > 0)
    }

    /// What the input method was working on stays as it is. Returns whether there was something.
    #[cfg(any(target_os = "linux", test))]
    pub fn keep_draft(&mut self) -> bool {
        self.edits.iter_mut().any(|e| std::mem::take(&mut e.1.draft) > 0)
    }

    /// Text from the clipboard or from an input method.
    pub fn insert(&mut self, text: &str) {
        self.is_dirty = true;
        if let Some(edit) = self.edit() {
            edit.insert(text.lines().next().unwrap_or_default());
        }
    }

    /// What is typed, where in it the caret is, and how many bytes before that are a draft; `None` when no text is.
    #[cfg(target_os = "macos")]
    pub fn typed(&self) -> Option<(&str, usize, usize)> {
        let id = self.focused().filter(|c| c.kind == Kind::Field)?.id;
        self.edits.iter().find(|e| e.0 == id).map(|e| (e.1.text.as_str(), e.1.caret, e.1.draft))
    }

    #[cfg(target_os = "macos")]
    pub fn replace_typed(&mut self, part: Range<usize>, text: &str, is_draft: bool) {
        (self.is_dirty, self.caret_visible) = (true, true);
        let is_number = self.focused().is_some_and(|c| c.id == id::QUALITY);
        let text: String = text.lines().next().unwrap_or_default().chars().filter(|c| !is_number || c.is_ascii_digit()).collect();
        if let Some(edit) = self.edit() {
            edit.replace(part, &text, is_draft);
        }
    }

    /// The window is on a display now that has another number of pixels for each point.
    #[cfg(target_os = "macos")]
    pub fn set_scale(&mut self, scale: f32) {
        (self.scale, self.is_dirty) = (scale, true);
    }

    /// Where the caret is, in pixels.
    #[cfg(target_os = "macos")]
    pub fn caret_place(&self) -> Rect {
        let Some(control) = self.focused() else { return Rect::default() };
        let (r, inset) = (self.px_rect(control.rect), self.px(9));
        let edit = self.edits.iter().find(|e| e.0 == control.id).map(|e| &e.1);
        let font = plain(self.px(14));
        let x = edit.map_or(0, |e| text::width(&e.text[..e.caret], font) - e.shift(r.width() - 2 * inset, font));
        Rect::new(r.l + inset + x, r.t, r.l + inset + x + 1, r.b)
    }

    fn record(&mut self, key: Option<Key>, modifiers: Modifiers) {
        let hotkey = match key {
            Some(Key::Backspace) if modifiers == Modifiers::NONE => Some(Hotkey::default()),
            Some(key) => Some(Hotkey::new(modifiers, key)).filter(|h| h.is_usable()),
            None => None,
        };
        let id = self.focused().map_or(0, |c| c.id);
        if let (Some(new), Some(shown)) = (hotkey, self.hotkeys.iter_mut().find(|h| h.0 == id)) {
            shown.1 = new;
        }
    }

    /// To the next thing that can be operated. Of several choices that is the one that is on.
    fn move_focus(&mut self, step: i32) {
        let count = self.layout.controls.len() as i32;
        let is_choice = |c: &Control| matches!(c.kind, Kind::Segment | Kind::Nav);
        let is_on = |c: &Control| if c.kind == Kind::Nav { c.id == id::NAV + self.page as i32 } else { c.on };
        let mut at = self.focus.map_or(-1, |i| i as i32);
        for _ in 0..count {
            at = (at + step).rem_euclid(count);
            let control = &self.layout.controls[at as usize];
            if self.is_used(control) && (!is_choice(control) || is_on(control)) {
                return self.set_focus(Some(at as usize));
            }
        }
    }

    /// The arrow keys go from one choice to the one beside it.
    fn move_choice(&mut self, step: i32) {
        let Some(at) = self.focus.filter(|&i| matches!(self.layout.controls[i].kind, Kind::Segment | Kind::Nav)) else { return };
        let next = (at as i32 + step) as usize;
        let (now, all) = (&self.layout.controls[at], &self.layout.controls);
        let crosses = |i: usize| all.get(i).is_none_or(|c| c.group);
        let is_beside = if step > 0 { !crosses(next) } else { !now.group };
        if is_beside && all.get(next).is_some_and(|c| c.kind == now.kind) {
            self.set_focus(Some(next));
            self.press(next);
        }
    }

    // ---- behaviour

    fn press(&mut self, at: usize) {
        let control = &mut self.layout.controls[at];
        let id = control.id;
        match control.kind {
            Kind::Switch => control.on = !control.on,
            Kind::Segment => {
                let all = &mut self.layout.controls;
                let first = (0..=at).rev().find(|&i| all[i].first).unwrap_or(at);
                let last = (at..all.len()).find(|&i| all[i].last).unwrap_or(at);
                (first..=last).for_each(|i| all[i].on = i == at);
            }
            Kind::Field | Kind::Shortcut => return,
            _ => {}
        }
        self.command(id);
    }

    fn command(&mut self, id: i32) {
        if self.is_start() {
            return self.start_command(id);
        }
        match id {
            id::OK => self.apply(),
            id::CANCEL => self.requests.push(Request::Close),
            id::BROWSE => self.browse(id::FOLDER),
            id::BROWSE_VIDEOS => self.browse(id::VIDEO_FOLDER),
            // These two at once, so that the user sees what they choose. Closing the window without saving takes it back.
            id::THEME..id::LANGUAGE => {
                let theme = self.chosen(id::THEME, &ThemeChoice::ALL);
                if theme != self.shown_theme {
                    self.shown_theme = theme;
                    self.requests.push(Request::Theme(theme));
                }
            }
            id::LANGUAGE..id::NAV => {
                let language = self.chosen(id::LANGUAGE, &Language::ALL);
                if language != strings::language() {
                    self.speak(language);
                }
            }
            id::WEBSITE => {
                let page = if strings::language() == Language::Vietnamese { "vi/" } else { "" };
                self.requests.push(Request::OpenWeb(format!("https://nhutruong-struct.github.io/snap-lite/{page}")));
            }
            id::UPDATE => self.requests.push(Request::Update),
            id::NAV..id::IMAGE_STAMP => {
                if let Some(&page) = Page::LISTED.get((id - id::NAV) as usize) {
                    self.show_page(page);
                }
            }
            _ => {}
        }
    }

    /// What is chosen in the start window counts at once: there is nothing to save or cancel.
    fn start_command(&mut self, id: i32) {
        let request = match id {
            id::OK => Request::TryCapture,
            id::CANCEL => Request::Close,
            id::CUSTOMIZE => Request::OpenSettings(Page::Pictures),
            id::CHANGE_SHORTCUT => Request::OpenSettings(Page::Shortcuts),
            id::SHOW_FILE => Request::ShowProgram,
            id::LIST_KEYS => Request::ListKeys(true),
            id::ALLOW_SCREEN => Request::Allow(Permission::Screen),
            id::ALLOW_PARTS => Request::Allow(Permission::Parts),
            id::AUTOSTART => {
                self.autostart = self.is_on(id::AUTOSTART);
                Request::Autostart(self.autostart)
            }
            id::SHOW_START => {
                let on = self.is_on(id::SHOW_START);
                settings(|s| s.show_start_window = on);
                Request::SaveNow
            }
            _ => {
                let language = self.chosen(id::LANGUAGE, &Language::ALL);
                if language == settings(|s| s.language) {
                    return;
                }
                settings(|s| s.language = language);
                self.speak(language);
                Request::SaveNow
            }
        };
        self.requests.push(request);
    }

    fn speak(&mut self, language: Language) {
        strings::set_language(language);
        self.rebuild();
        self.requests.push(Request::Language);
    }

    fn text_in(&self, id: i32) -> &str {
        self.edits.iter().find(|e| e.0 == id).map_or("", |e| e.1.text.trim())
    }

    fn browse(&mut self, id: i32) {
        self.requests.push(Request::Browse(id, self.text_in(id).into()));
    }

    pub fn folder_chosen(&mut self, id: i32, folder: &Path) {
        self.is_dirty = true;
        if let Some(edit) = self.edits.iter_mut().find(|e| e.0 == id) {
            edit.1 = Edit::new(&folder.to_string_lossy());
        }
    }

    /// Shows the page with a box and says what is wrong with what is in it.
    fn fail(&mut self, id: i32, text: &str) {
        let the_box = self.find(id);
        if let Some(page) = the_box.and_then(|i| self.layout.controls[i].page) {
            self.show_page(page);
        }
        self.set_focus(the_box);
        self.requests.push(Request::Warn(text.to_owned()));
    }

    /// The folder in a box, or what is wrong with it. It is there afterwards.
    fn usable_folder(&self, id: i32) -> Result<PathBuf, String> {
        let folder = PathBuf::from(self.text_in(id));
        if !folder.is_absolute() {
            return Err(strings::folder_must_be_full_path().to_owned());
        }
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        fs::create_dir_all(&folder).map(|()| folder).map_err(|e| strings::folder_unusable(&e.to_string()))
    }

    fn chosen_setup(&self) -> RecordingSetup {
        let was = self.shown_setup;
        let is_known = !self.desktop.clicks_unknown;
        RecordingSetup {
            fps: if self.is_on(id::FPS_60) { 60 } else { 30 },
            countdown: self.chosen(id::COUNTDOWN, &COUNTDOWNS),
            system_sound: self.is_on(id::SYSTEM_SOUND),
            microphone: self.is_on(id::MICROPHONE),
            pointer: self.is_on(id::POINTER),
            // What is not shown stays as it was, for the desktop where it means something.
            click_mark: if is_known { self.is_on(id::CLICK_MARK) } else { was.click_mark },
            click_sound: if is_known { self.is_on(id::CLICK_SOUND) } else { was.click_sound },
            gif: self.is_on(id::GIF),
            stamp: self.chosen(id::VIDEO_STAMP, &StampPlace::ALL),
        }
    }

    /// Checks the input and stores it, or tells the user what is wrong.
    fn apply(&mut self) {
        let boxes = [id::REGION, id::SCREEN, id::RECORD, id::PAUSE];
        let keys = boxes.map(|id| self.hotkeys.iter().find(|h| h.0 == id).map_or(Hotkey::default(), |h| h.1));
        for i in 1..keys.len() {
            if keys[i].is_set() && keys[..i].contains(&keys[i]) {
                return self.fail(boxes[i], strings::shortcuts_must_differ());
            }
        }
        let folder = match self.usable_folder(id::FOLDER) {
            Ok(folder) => folder,
            Err(reason) => return self.fail(id::FOLDER, &reason),
        };
        let video_folder = match self.usable_folder(id::VIDEO_FOLDER) {
            Ok(folder) => folder,
            Err(reason) => return self.fail(id::VIDEO_FOLDER, &reason),
        };
        let Some(quality) = self.text_in(id::QUALITY).parse().ok().filter(|q| (10..=100).contains(q)) else {
            return self.fail(id::QUALITY, strings::quality_out_of_range());
        };
        let (watermark, watermark_text) = (self.is_on(id::WATERMARK), self.text_in(id::WATERMARK_TEXT).to_owned());
        if !watermark::is_usable(&watermark_text, watermark) {
            return self.fail(id::WATERMARK_TEXT, &strings::watermark_needs_text(watermark::MAX_LETTERS));
        }

        let setup = self.chosen_setup();
        let mut new = settings(|s| s.clone());
        [new.region_hotkey, new.screen_hotkey, new.record_hotkey, new.pause_hotkey] = keys;
        if setup != self.shown_setup {
            new.recording = setup; // else keep what was chosen on the recording bar meanwhile
        }
        new.video_folder = video_folder;
        new.show_video_in_folder = self.is_on(id::SHOW_VIDEO);
        new.save_folder = folder;
        new.format = if self.is_on(id::JPG) { ImageFormat::Jpg } else { ImageFormat::Png };
        new.jpeg_quality = quality;
        new.ask_where_to_save = self.is_on(id::ASK);
        new.notify_after_save = self.is_on(id::NOTIFY);
        // What is not shown stays as it was, for the desktop where it means something.
        if !self.desktop.pointer_unknown {
            new.capture_cursor = self.is_on(id::CURSOR);
        }
        new.include_taskbar = self.is_on(id::TASKBAR);
        new.capture_sound = self.is_on(id::CAPTURE_SOUND);
        new.magnifier = self.is_on(id::MAGNIFIER);
        new.image_stamp = self.chosen(id::IMAGE_STAMP, &StampPlace::ALL);
        (new.watermark, new.watermark_text) = (watermark, watermark_text);
        new.language = self.chosen(id::LANGUAGE, &Language::ALL);
        new.theme = self.chosen(id::THEME, &ThemeChoice::ALL);
        strings::set_language(new.language);
        settings(|s| *s = new);
        let is_listed = self.is_on(id::LIST_KEYS);
        if self.desktop.keys == Keys::Listed(!is_listed) {
            self.requests.push(Request::ListKeys(is_listed));
        }
        let shortcut = self.is_on(id::SHORTCUT);
        if self.desktop.shortcut == Some(!shortcut) {
            self.requests.push(Request::Shortcut(shortcut));
        }
        let autostart = self.is_on(id::AUTOSTART);
        self.requests.push(Request::Save((autostart != self.autostart).then_some(autostart)));
    }

    // ---- how it looks

    /// `icon` gives the picture of the app in a size of at least so many pixels: how large it is, and its pixels as 0xAARRGGBB.
    pub fn paint(&self, s: &mut Surface, p: &Palette, icon: impl Fn(i32) -> (i32, Vec<u32>)) {
        let (all, thin) = (Rect::new(0, 0, self.size().0, self.size().1), self.px(1).max(1));
        let cards = || self.layout.cards.iter().filter(|c| c.page == self.page);
        s.fill(all, p.page);
        if !self.is_start() {
            s.fill(Rect { r: self.px(NAV_WIDTH), ..all }, p.side);
        }
        {
            let g = &mut Canvas::new(s, Align::Edges);
            for card in cards() {
                g.bordered_rect(self.px_rect(card.rect), self.px(8) as f32, p.card, p.border);
            }
            for track in self.tracks() {
                g.bordered_rect(track, self.px(7) as f32, p.track, p.border);
            }
            for (glyph, rect) in &self.layout.icons {
                icons::draw(g, *glyph, self.px_rect(*rect), p.text_dim, 0.9 * self.scale, 0);
            }
        }
        for card in cards() {
            for y in (card.rect.t + card.row..card.rect.b).step_by(card.row as usize) {
                let (left, right) = (self.px(self.layout.inner()), self.px(self.layout.inner_right()));
                s.fill(Rect::new(left, self.px(y), right, self.px(y) + thin), p.border);
            }
        }
        for (i, control) in self.layout.controls.iter().enumerate() {
            if self.is_shown(control) {
                self.paint_control(s, p, i, control);
            }
        }
        let (top, size) = match self.page {
            Page::Start => START_ICON,
            Page::About => ABOUT_ICON,
            _ => return,
        };
        paint_icon(s, Rect::from_size(self.px(self.layout.left), self.px(top), self.px(size), self.px(size)), p.page, icon);
    }

    fn paint_control(&self, s: &mut Surface, p: &Palette, i: usize, c: &Control) {
        let (r, scale, is_enabled) = (self.px_rect(c.rect), self.scale, self.is_enabled(c));
        let (is_hover, is_focused) = (self.hover == Some(i) && is_enabled, self.focus == Some(i));
        let is_on = if c.kind == Kind::Nav { c.id == id::NAV + self.page as i32 } else { c.on };
        let d = |length: f32| length * scale;
        let thin = self.px(1).max(1);
        let font = |size| {
            let font = Font { typed: matches!(c.kind, Kind::Primary | Kind::Title), ..Font::label(self.px(size)) };
            // The name of a language is written as it is written there.
            if c.own_font { Font { japanese: c.text == Language::Japanese.name(), ..font } } else { font }
        };
        let mut ink = if is_enabled { p.text } else { p.switch_off };
        let (mut area, mut size, mut centred) = (r, 14, false);
        {
            let g = &mut Canvas::new(s, Align::Edges);
            match c.kind {
                Kind::Header | Kind::Hint => (size, ink) = (12, p.text_dim),
                Kind::Title => size = 22,
                Kind::Label | Kind::Paragraph => {}
                Kind::Field | Kind::Shortcut | Kind::Key => {
                    let is_active = is_focused && c.kind != Kind::Key;
                    let border = if is_active { 2 * thin } else { thin };
                    g.round_rect(r, d(6.0), if is_active { p.accent } else { p.field_border });
                    g.round_rect(r.inflate(-border), (d(6.0) - border as f32).max(1.0), p.field);
                    (area, centred) = (r.inflate(-self.px(3)), c.kind == Kind::Key);
                }
                Kind::Button => {
                    g.bordered_rect(r, d(6.0), if is_hover { p.hover } else { p.card }, p.field_border);
                    centred = true;
                }
                Kind::Primary => {
                    g.round_rect(r, d(6.0), if is_hover { p.accent_hover } else { p.accent });
                    (ink, centred) = (p.on_accent, true);
                }
                Kind::Segment => {
                    centred = true;
                    let inner = r.inflate(-self.px(2));
                    if is_on {
                        g.round_rect(inner, d(5.0), if is_enabled { p.accent } else { p.hover });
                    } else if is_hover {
                        g.round_rect(inner, d(5.0), p.hover);
                    }
                    if is_on && is_enabled {
                        ink = p.on_accent;
                    }
                    if c.place != StampPlace::None {
                        paint_place(g, r, c.place, ink, scale);
                    }
                }
                Kind::Switch => {
                    self.paint_switch(g, p, r, [is_on, is_hover, is_enabled]);
                    area.r -= self.px(48);
                }
                Kind::Nav => {
                    if is_on || is_hover {
                        g.round_rect(r, d(6.0), if is_on { p.card } else { p.hover });
                    }
                    if is_on {
                        g.round_rect(Rect::from_size(r.l, r.t + r.height() / 4, self.px(3), r.height() / 2), d(1.0), p.accent);
                    }
                    if let Some(icon) = c.icon {
                        let at = Rect::from_size(r.l + self.px(10), r.t, self.px(24), r.height());
                        icons::draw(g, icon, at, if is_on { p.accent } else { p.text_dim }, 0.9 * scale, 0);
                    }
                    area.l += self.px(42);
                }
            }
            if is_focused && self.shows_focus && !matches!(c.kind, Kind::Field | Kind::Shortcut) {
                let on_accent = c.kind == Kind::Primary || (c.kind == Kind::Segment && is_on);
                let (x, y) = (r.l as f32 + d(1.0), r.t as f32 + d(1.0));
                let (w, h) = (r.width() as f32 - d(2.0), r.height() as f32 - d(2.0));
                g.round_frame(if on_accent { p.text } else { p.accent }, d(2.0), x, y, w, h, d(5.0));
            }
        }
        match c.kind {
            Kind::Field => self.paint_field(s, p, c, r, is_focused),
            Kind::Shortcut => {
                let shown = self.hotkeys.iter().find(|h| h.0 == c.id).map_or(String::new(), |h| h.1.shown());
                area = r.inflate(-self.px(9));
                paint_line(s, &shown, area, r, plain(self.px(14)), ink, false);
            }
            Kind::Paragraph => {
                let (font, mut y) = (font(12), r.t);
                for line in text::wrap(&c.text, r.width(), font) {
                    text::draw(s, &line, r.l, y, font, p.text_dim);
                    y += text::line_height(font) + thin;
                }
            }
            _ if c.place != StampPlace::None => {}
            _ => {
                let (words, font) = self.fit(&c.text, area.width() - if centred { self.px(4) } else { 0 }, size, c.shortened, font);
                paint_line(s, &words, area, r, font, ink, centred);
            }
        }
    }

    /// Fonts are not equally wide everywhere: a text that needs more room than there is gets a little smaller, then shorter.
    fn fit(&self, text: &str, room: i32, size: i32, shortened: Shortened, font: impl Fn(i32) -> Font) -> (String, Font) {
        let sizes = if shortened == Shortened::Never { size - 3..=size } else { size..=size };
        if let Some(fitting) = sizes.clone().rev().map(&font).find(|&f| text::width(text, f) <= room) {
            return (text.to_owned(), fitting);
        }
        let font = font(*sizes.start());
        (shorten(text, room, font, shortened == Shortened::InPath), font)
    }

    fn paint_switch(&self, g: &mut Canvas, p: &Palette, r: Rect, [is_on, is_hover, is_enabled]: [bool; 3]) {
        let pill = Rect::from_size(r.r - self.px(40), r.t + (r.height() - self.px(22)) / 2, self.px(40), self.px(22));
        let (round, knob) = (pill.height() as f32 / 2.0, self.px(14));
        let off = if is_enabled { p.switch_off } else { p.field_border };
        if is_on {
            let color = match is_hover {
                _ if !is_enabled => p.field_border,
                true => p.accent_hover,
                false => p.accent,
            };
            g.round_rect(pill, round, color);
        } else {
            g.round_rect(pill, round, off);
            g.round_rect(pill.inflate(-self.px(1).max(1)), round, if is_hover { p.hover } else { p.card });
        }
        let left = if is_on { pill.r - knob - self.px(4) } else { pill.l + self.px(4) };
        let top = pill.t as f32 + (pill.height() - knob) as f32 / 2.0;
        g.fill_ellipse(if is_on { p.on_accent } else { off }, left as f32, top, knob as f32, knob as f32);
    }

    fn paint_field(&self, s: &mut Surface, p: &Palette, c: &Control, r: Rect, is_focused: bool) {
        let Some((_, edit)) = self.edits.iter().find(|e| e.0 == c.id) else { return };
        let (font, inside) = (plain(self.px(14)), Rect { l: r.l + self.px(9), r: r.r - self.px(9), ..r });
        // What does not fit is out of sight on the left while it is changed, else on the right.
        let shift = if is_focused { edit.shift(inside.width(), font) } else { 0 };
        let (x, y, height) = (inside.l - shift, text::centre(r.t, r.height(), font), text::line_height(font));
        let s = &mut s.clip(inside);
        if is_focused && edit.is_marked {
            s.fill(Rect::from_size(x, y, text::width(&edit.text, font), height).intersect(inside), p.accent);
        }
        text::draw(s, &edit.text, x, y, font, if is_focused && edit.is_marked { p.on_accent } else { p.text });
        if edit.draft > 0 {
            let [start, end] = [edit.caret - edit.draft, edit.caret].map(|at| x + text::width(&edit.text[..at], font));
            let thin = self.px(1).max(1);
            s.fill(Rect::new(start, y + height - thin, end, y + height).intersect(inside), p.text);
        }
        if is_focused && self.caret_visible && !edit.is_marked {
            let at = x + text::width(&edit.text[..edit.caret], font);
            s.fill(Rect::from_size(at, y, self.px(1).max(1), height).intersect(inside), p.text);
        }
    }

    /// The tracks behind choices that belong together.
    fn tracks(&self) -> Vec<Rect> {
        let mut all: Vec<Rect> = Vec::new();
        for c in self.layout.controls.iter().filter(|c| c.kind == Kind::Segment && self.is_shown(c)) {
            match all.last_mut() {
                Some(track) if !c.first => track.r = c.rect.r,
                _ => all.push(c.rect),
            }
        }
        all.into_iter().map(|r| self.px_rect(r)).collect()
    }
}

fn layout_of(page: Page, autostart: bool, desktop: &Desktop, program: &str) -> Layout {
    settings(|s| match page {
        Page::Start => Layout::start(s, autostart, desktop, program),
        _ => Layout::settings(s, autostart, env!("CARGO_PKG_VERSION"), desktop),
    })
}

/// What the user enters: in the same font in every language.
fn plain(px: i32) -> Font {
    Font { px, typed: false, japanese: false }
}

fn paint_line(s: &mut Surface, words: &str, area: Rect, line: Rect, font: Font, ink: u32, centred: bool) {
    let x = if centred { area.l + (area.width() - text::width(words, font)) / 2 } else { area.l };
    text::draw(s, words, x, text::centre(line.t, line.height(), font), font, ink);
}

fn paint_icon(s: &mut Surface, r: Rect, ground: u32, icon: impl Fn(i32) -> (i32, Vec<u32>)) {
    let (size, pixels) = icon(r.width());
    if size <= 0 || pixels.len() != (size * size) as usize {
        return;
    }
    let (mut picture, mut fitting) = (Bitmap::new(size, size), Bitmap::new(r.width(), r.height()));
    for (to, &pixel) in picture.iter_mut().zip(&pixels) {
        *to = Premultiplied::new(pixel).over(ground & 0x00FF_FFFF);
    }
    let area = fitting.bounds();
    Scaler::new((size, size), (r.width(), r.height())).scale(&picture, Point::default(), area, &mut fitting);
    for y in 0..r.height() {
        s.row(r.l, r.t + y, r.width()).copy_from_slice(fitting.row(0, y, r.width()));
    }
}

/// A small picture with a mark where the date and time go.
fn paint_place(g: &mut Canvas, button: Rect, place: StampPlace, ink: u32, k: f32) {
    let (w, h) = (20.0 * k, 14.0 * k);
    let (x, y) = (button.l as f32 + (button.width() as f32 - w) / 2.0, button.t as f32 + (button.height() as f32 - h) / 2.0);
    g.round_frame(ink, 1.25 * k, x, y, w, h, 2.5 * k);
    let (mark_w, mark_h, inset) = (scaled(6.0, k), scaled(3.0, k), 2.5 * k);
    let (column, is_top) = ((place as i32 - 1) % 3, (place as i32) <= StampPlace::TopRight as i32);
    let left = x + inset + column as f32 * (w - 2.0 * inset - mark_w as f32) / 2.0;
    let top = if is_top { y + inset } else { y + h - inset - mark_h as f32 };
    g.round_rect(Rect::from_size(left.round() as i32, top.round() as i32, mark_w, mark_h), k.max(1.0), ink);
}

/// Leaves out letters at the end, or in the middle of a path before the name of the file.
fn shorten(text: &str, room: i32, font: Font, in_path: bool) -> String {
    let keeps = if in_path { text.rfind(['/', '\\']).unwrap_or(text.len()) } else { text.len() };
    let (start, end) = text.split_at(keeps);
    let cut = start.char_indices().rev().map(|(i, _)| format!("{}…{end}", &start[..i])).find(|t| text::width(t, font) <= room);
    cut.unwrap_or_else(|| if in_path { shorten(end.trim_start_matches(['/', '\\']), room, font, false) } else { "…".into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::install_for_tests;

    /// The key for commands.
    const COMMAND: Modifiers = if cfg!(target_os = "macos") { Modifiers::WIN } else { Modifiers::CTRL };

    fn view(page: Page) -> View {
        install_for_tests();
        View::settings(page, 1.0, false, Desktop::usual(String::new()))
    }

    fn middle(v: &View, id: i32) -> Point {
        v.middle_of(id)
    }

    fn click(v: &mut View, id: i32) {
        let p = middle(v, id);
        v.mouse_down(p);
        v.mouse_up(p);
    }

    fn press(v: &mut View, key: Key, modifiers: Modifiers) {
        let text = if let Key::Char(c) = key { Some(c.to_ascii_lowercase()) } else { None };
        v.key_down(Pressed { key: Some(key), modifiers, is_tab: false, is_repeated: false, text });
    }

    fn tab(v: &mut View) {
        v.key_down(Pressed { key: None, modifiers: Modifiers::NONE, is_tab: true, is_repeated: false, text: None });
    }

    #[test]
    fn one_choice_is_on_and_a_gif_has_no_sound() {
        let mut v = view(Page::Recording);
        assert!(v.is_on(id::MP4));
        click(&mut v, id::GIF);
        assert!(v.is_on(id::GIF) && !v.is_on(id::MP4));
        let before = v.is_on(id::MICROPHONE);
        click(&mut v, id::MICROPHONE);
        assert_eq!(v.is_on(id::MICROPHONE), before, "it is switched off with GIF");
        click(&mut v, id::MP4);
        click(&mut v, id::MICROPHONE);
        assert_ne!(v.is_on(id::MICROPHONE), before);
    }

    #[test]
    fn the_pointer_is_not_offered_where_pictures_never_show_it() {
        install_for_tests();
        let desktop = Desktop { pointer_unknown: true, ..Desktop::usual(String::new()) };
        let v = View::settings(Page::Pictures, 1.0, false, desktop);
        assert!(v.find(id::CURSOR).is_none());
        assert!(v.find(id::TASKBAR).is_some() && v.find(id::MAGNIFIER).is_some());
    }

    #[test]
    fn what_is_not_shown_about_clicks_stays_as_it_was() {
        install_for_tests();
        let desktop = Desktop { clicks_unknown: true, ..Desktop::usual(String::new()) };
        let mut v = View::settings(Page::Recording, 1.0, false, desktop);
        assert!(v.find(id::CLICK_MARK).is_none() && v.find(id::CLICK_SOUND).is_none());
        for (click_mark, click_sound) in [(true, false), (false, true)] {
            (v.shown_setup.click_mark, v.shown_setup.click_sound) = (click_mark, click_sound);
            assert_eq!(v.chosen_setup(), v.shown_setup);
        }
        let was = v.shown_setup;
        click(&mut v, id::POINTER);
        assert_eq!(v.chosen_setup(), RecordingSetup { pointer: !was.pointer, ..was });
    }

    #[test]
    fn a_box_records_shortcuts_but_no_plain_letters() {
        let mut v = view(Page::Shortcuts);
        click(&mut v, id::REGION);
        assert_eq!(v.take_requests(), [Request::RecordShortcut(true)]);
        press(&mut v, Key::Char('K'), Modifiers { alt: true, ..Modifiers::CTRL });
        let shown = |v: &View| v.hotkeys.iter().find(|h| h.0 == id::REGION).unwrap().1.to_string();
        assert_eq!(shown(&v), "Ctrl+Alt+K");
        press(&mut v, Key::Char('K'), Modifiers::NONE);
        assert_eq!(shown(&v), "Ctrl+Alt+K");
        press(&mut v, Key::Backspace, Modifiers::NONE);
        assert_eq!(shown(&v), "");
        tab(&mut v);
        assert!(v.is_recording_shortcut(), "the next box");
        click(&mut v, id::NAV);
        assert_eq!(v.take_requests(), [Request::RecordShortcut(false)]);
    }

    #[test]
    fn a_text_can_be_changed() {
        let mut v = view(Page::Pictures);
        click(&mut v, id::QUALITY);
        press(&mut v, Key::Char('A'), COMMAND);
        press(&mut v, Key::Char('7'), Modifiers::NONE);
        press(&mut v, Key::Char('X'), Modifiers::NONE);
        press(&mut v, Key::Char('5'), Modifiers::NONE);
        assert_eq!(v.text_in(id::QUALITY), "75", "only digits go in");
        press(&mut v, Key::Backspace, Modifiers::NONE);
        press(&mut v, Key::Home, Modifiers::NONE);
        press(&mut v, Key::Char('1'), Modifiers::NONE);
        assert_eq!(v.text_in(id::QUALITY), "17");
        v.folder_chosen(id::FOLDER, Path::new("/tmp/Ảnh"));
        click(&mut v, id::FOLDER);
        press(&mut v, Key::End, Modifiers::NONE);
        press(&mut v, Key::Left, Modifiers::NONE);
        press(&mut v, Key::Backspace, Modifiers::NONE);
        assert_eq!(v.text_in(id::FOLDER), "/tmp/Ảh");
    }

    #[test]
    fn what_an_input_method_works_on_is_shown_and_never_lost() {
        let mut v = view(Page::Pictures);
        v.folder_chosen(id::FOLDER, Path::new("/tmp/"));
        click(&mut v, id::FOLDER);
        press(&mut v, Key::End, Modifiers::NONE);
        ["A", "An", "Anh", "Ảnh"].iter().for_each(|draft| v.compose(draft));
        assert!(v.is_composing());
        v.compose("");
        v.insert("Ảnh ");
        v.compose("tết");
        click(&mut v, id::QUALITY);
        assert!(!v.is_composing());
        assert_eq!(v.text_in(id::FOLDER), "/tmp/Ảnh tết");
        press(&mut v, Key::Char('A'), COMMAND);
        v.compose("8");
        assert!(v.keep_draft() && !v.keep_draft());
        v.compose("5");
        assert_eq!(v.text_in(id::QUALITY), "85", "what was kept is not replaced");
        press(&mut v, Key::Char('A'), COMMAND);
        v.compose("7");
        assert_eq!(v.text_in(id::QUALITY), "7", "what is marked goes away");
    }

    #[test]
    fn what_is_wrong_is_said_on_its_page() {
        let mut v = view(Page::About);
        v.edits.iter_mut().find(|e| e.0 == id::VIDEO_FOLDER).unwrap().1 = Edit::new("videos");
        let folder = std::env::temp_dir().join("snaplite-test-pictures");
        v.folder_chosen(id::FOLDER, &folder);
        v.command(id::OK);
        assert_eq!(v.page, Page::Recording);
        assert!(v.is_typing());
        assert!(matches!(&v.take_requests()[..], [Request::Warn(_)]));
        let _ = fs::remove_dir(folder);
    }

    #[test]
    fn the_keyboard_reaches_everything_on_a_page() {
        let mut v = view(Page::Pictures);
        let mut visited = vec![];
        for _ in 0..30 {
            tab(&mut v);
            visited.push(v.focused().unwrap().id);
        }
        for id in [id::NAV, id::FOLDER, id::BROWSE, id::PNG, id::QUALITY, id::ASK, id::MAGNIFIER, id::OK, id::CANCEL] {
            assert!(visited.contains(&id), "{id}");
        }
        assert!(!visited.contains(&id::JPG) && !visited.contains(&id::GIF));
        // The arrow keys choose.
        v.set_focus(v.find(id::NAV));
        press(&mut v, Key::Down, Modifiers::NONE);
        assert_eq!(v.page, Page::Recording);
        v.set_focus(v.find(id::MP4));
        press(&mut v, Key::Left, Modifiers::NONE);
        assert!(v.is_on(id::MP4));
        press(&mut v, Key::Right, Modifiers::NONE);
        assert!(v.is_on(id::GIF));
    }

    #[test]
    fn every_page_is_painted_and_nothing_goes_wrong_in_any_scale() {
        for scale in [1.0, 1.25, 2.0] {
            let mut v = View { scale, ..view(Page::Pictures) };
            let (w, h) = v.size();
            let mut pictures = Vec::new();
            for page in Page::LISTED {
                v.show_page(page);
                let mut picture = Bitmap::new(w, h);
                v.paint(&mut picture.surface(), &Palette::LIGHT, |size| (size, vec![0xFF12_3456; (size * size) as usize]));
                pictures.push(picture.to_vec());
            }
            assert!(pictures.windows(2).all(|p| p[0] != p[1]));
        }
    }

    #[test]
    fn long_paths_lose_folders_in_the_middle() {
        install_for_tests();
        let (font, path) = (Font::label(12), "/home/someone/with/many/folders/inside/each/other/SnapLite.AppImage");
        let short = shorten(path, 220, font, true);
        assert!(short.ends_with("…/SnapLite.AppImage") && short.starts_with("/home"), "{short}");
        assert!(text::width(&short, font) <= 220);
        assert!(shorten("SnapLite is a program", 60, font, false).ends_with('…'));
    }

    #[test]
    fn choices_that_belong_together_have_one_track() {
        let v = view(Page::General);
        assert_eq!(v.tracks().len(), 2);
    }
}
