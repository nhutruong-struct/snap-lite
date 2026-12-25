//! The window for the settings, and the one that says that SnapLite runs. What is in them is shared with other systems; here is the
//! window around it.

use std::cell::RefCell;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::strings;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::NotifyMode;

use super::clipboard::{self, Content};
use super::event_loop::{self, Timer};
use super::input_method::Writer;
use super::pane::Pane;
use super::x::{self, Kind, x};
use super::{app, app_icon, appearance, autostart, crash, desktop_shortcut, dialog, files, input_method, keys, mouse, screen, trim_memory};
use crate::settings_layout::{Desktop, Page};
use crate::settings_view::{Pressed, Request, View};
use crate::state::{self, settings};
use crate::update;

const CARET_MS: u32 = 530;

struct Window {
    pane: Pane,
    view: View,
    /// Whether the keyboard belongs to it.
    is_active: bool,
    /// What it had taken over when it was looked at last: all shortcuts, and the input method.
    records: bool,
    types: bool,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
    static CARET: Timer = const { Timer::new() };
}

/// `None` when there is no window.
fn with<R>(use_it: impl FnOnce(&mut Window) -> R) -> Option<R> {
    CURRENT.with(|current| current.try_borrow_mut().ok()?.as_mut().map(use_it))
}

fn window() -> u32 {
    with(|w| w.pane.window).unwrap_or(0)
}

/// Whether the settings are open, not the start window.
pub fn is_open() -> bool {
    with(|w| !w.view.is_start()).unwrap_or(false)
}

pub fn open(page: Page, desktop: Desktop) {
    if is_open() {
        if page != Page::Pictures {
            act(|view| view.show_page(page));
        }
        return x::activate(window());
    }
    close_start();
    create(strings::settings_title(), |scale| View::settings(page, scale, autostart::is_on(), desktop));
}

/// Tells that SnapLite runs, what to press and where to find it. Settings that are open come to the front instead.
pub fn open_start(desktop: Desktop) {
    if window() != 0 {
        act(|view| {
            if view.is_start() {
                view.show_desktop(desktop);
            }
        });
        return x::activate(window());
    }
    create("SnapLite", |scale| View::start(scale, autostart::is_on(), desktop, &autostart::program()));
}

/// Shows what else is known about the system by now.
pub fn refresh(desktop: Desktop) {
    act(|view| view.show_desktop(desktop));
}

pub fn close_start() {
    if window() != 0 && !is_open() {
        close();
    }
}

fn create(title: &str, view: impl FnOnce(f32) -> View) {
    let monitor = screen::monitor_at(Rect::at(mouse()));
    let view = view(monitor.scale);
    let (width, height) = view.size();
    let area = Rect::in_middle(monitor.work, monitor.work, width, height);
    let pane = match Pane::new(Kind::Dialog, title, area) {
        Ok(pane) => pane,
        Err(why) => return crash::log(&why),
    };
    let window = pane.window;
    CURRENT.set(Some(Window { pane, view, is_active: false, records: false, types: false }));
    event_loop::listen(window, on_event);
    repaint();
    x::show(window);
    x::activate(window);
    blink();
}

fn close() {
    let Some(window) = CURRENT.take() else { return };
    CARET.with(Timer::stop);
    input_method::close();
    if window.records {
        x::let_go();
        app::resume_hotkeys();
    }
    // What was only tried out is taken back.
    let (theme, language) = settings(|s| (s.theme, s.language));
    appearance::choose(theme);
    strings::set_language(language);
    drop(window);
    trim_memory();
}

/// The colours are others now.
pub fn repaint() {
    with(|w| {
        let size = w.view.size();
        if w.pane.size() != size {
            w.pane.resize(size.0, size.1);
        }
        w.view.take_dirty();
        w.pane.paint(|s| w.view.paint(s, appearance::colors(), app_icon));
        x().flush();
    });
}

fn blink() {
    CARET.with(|t| {
        t.start(CARET_MS, || {
            if with(|w| w.is_active && w.view.is_typing()) == Some(true) {
                act(View::blink_caret);
            }
            if window() != 0 {
                blink();
            }
        });
    });
}

/// Tells the view something, then shows what changed and does what it asks for.
fn act(tell: impl FnOnce(&mut View)) {
    let Some(requests) = with(|w| {
        tell(&mut w.view);
        w.view.take_requests()
    }) else {
        return;
    };
    if with(|w| w.view.is_composing()) != Some(true) {
        input_method::leave_draft();
    }
    follow_keyboard();
    requests.into_iter().for_each(perform);
    if with(|w| w.view.take_dirty()) == Some(true) {
        repaint();
    }
}

/// Every key goes to a box that waits for a shortcut, and only text goes through the input method.
fn follow_keyboard() {
    let Some((window, records, types, before)) = with(|w| {
        let (records, types) = (w.is_active && w.view.is_recording_shortcut(), w.is_active && w.view.is_typing());
        let before = (std::mem::replace(&mut w.records, records), std::mem::replace(&mut w.types, types));
        (w.pane.window, records, types, before)
    }) else {
        return;
    };
    match (before.0, records) {
        (false, true) => {
            app::suspend_hotkeys();
            x::grab_keyboard(window);
        }
        (true, false) => {
            x::let_go();
            app::resume_hotkeys();
        }
        _ => {}
    }
    match (before.1, types) {
        (false, true) => start_typing(),
        (true, false) => {
            input_method::stop();
            keep_draft();
        }
        _ => {}
    }
}

fn start_typing() {
    input_method::start(Writer { write: |text| act(|view| view.insert(text)), draft: |text| act(|view| view.compose(text)) });
}

/// The input method has forgotten what it was working on here.
fn keep_draft() {
    if with(|w| w.view.keep_draft()) == Some(true) {
        repaint();
    }
}

/// The input method was needed elsewhere for a while.
pub fn type_again() {
    if with(|w| w.types) == Some(true) {
        keep_draft();
        start_typing();
    }
}

fn perform(request: Request) {
    match request {
        Request::Close => close(),
        Request::Save(starts_alone) => save(starts_alone),
        Request::SaveNow => {
            app::save_settings();
            app::on_settings_saved();
        }
        Request::Autostart(on) => autostart::set(on),
        Request::Shortcut(on) => desktop_shortcut::set(on),
        Request::Allow(_) => {} // nothing has to be allowed first
        Request::ListKeys(on) => app::list_hotkeys(on),
        Request::Theme(theme) => {
            appearance::choose(theme);
            repaint();
        }
        Request::Language => {
            let title = with(|w| if w.view.is_start() { "SnapLite" } else { strings::settings_title() });
            if let Some(title) = title {
                x().set_text(window(), x().atoms._NET_WM_NAME, title);
            }
            repaint();
        }
        Request::Browse(id, start) => {
            if let Some(folder) = files::pick_folder(window(), &start) {
                act(|view| view.folder_chosen(id, &folder));
            }
        }
        Request::OpenWeb(page) => files::open(&page),
        Request::Update => update::press(),
        Request::Warn(text) => {
            repaint();
            dialog::message(window(), &text);
        }
        Request::RecordShortcut(_) => {} // seen by `follow_keyboard`, which also knows whether the window is in use
        Request::TryCapture => app::try_capture(),
        Request::OpenSettings(page) => app::open_settings(page),
        Request::ShowProgram => files::show(&autostart::program()),
        Request::Paste => {
            if let Some(text) = clipboard::read_text() {
                act(|view| view.insert(&text));
            }
        }
        Request::Copy(text) => _ = Content::text(&text).hand_over(),
    }
}

fn save(starts_alone: Option<bool>) {
    if let Some(on) = starts_alone {
        autostart::set(on);
    }
    if let Err(e) = state::save() {
        crash::log(&format!("settings: {e}"));
        return dialog::message(window(), &e.to_string());
    }
    // A click on the button has left the box for a shortcut, and that took the old shortcuts again.
    let has_old_ones = with(|w| !w.records) == Some(true);
    close();
    if has_old_ones {
        app::resume_hotkeys();
    }
    app::on_settings_saved();
}

fn on_event(event: &Event) {
    match event {
        Event::Expose(e) if e.count == 0 => _ = with(|w| w.pane.show_again()),
        Event::FocusIn(e) if e.mode != NotifyMode::GRAB => set_active(true),
        // Its own hold on the keyboard is no reason.
        Event::FocusOut(e) if e.mode != NotifyMode::GRAB && e.mode != NotifyMode::UNGRAB => set_active(false),
        Event::MotionNotify(e) => {
            act(|view| view.mouse_move(Point::new(e.event_x.into(), e.event_y.into())));
            if let Some((window, cursor)) = with(|w| (w.pane.window, w.view.cursor())) {
                x::set_cursor(window, cursor);
            }
        }
        Event::LeaveNotify(_) => act(View::mouse_left),
        Event::ButtonPress(e) => {
            x().time.set(e.time);
            if e.detail == 1 {
                act(|view| view.mouse_down(Point::new(e.event_x.into(), e.event_y.into())));
            }
        }
        Event::ButtonRelease(e) => {
            x().time.set(e.time);
            if e.detail == 1 {
                act(|view| view.mouse_up(Point::new(e.event_x.into(), e.event_y.into())));
            }
        }
        Event::KeyPress(e) => {
            let press = keys::press(e);
            if with(|w| w.types) == Some(true) && input_method::takes(&press, false) {
                return;
            }
            let pressed = Pressed {
                key: press.key,
                modifiers: press.modifiers,
                is_tab: matches!(press.symbol, keys::TAB | keys::TAB_BACK),
                is_repeated: press.is_repeated,
                text: if with(|w| w.types) == Some(true) { press.text() } else { None },
            };
            act(|view| view.key_down(pressed));
        }
        Event::KeyRelease(e) => {
            keys::release(e);
            if with(|w| w.types) == Some(true) {
                input_method::takes(&keys::look_at(e), true);
            }
        }
        Event::ClientMessage(e) if e.data.as_data32()[0] == x().atoms.WM_DELETE_WINDOW => close(),
        _ => {}
    }
}

fn set_active(on: bool) {
    if with(|w| std::mem::replace(&mut w.is_active, on) != on) == Some(true) {
        follow_keyboard();
        repaint();
    }
}
