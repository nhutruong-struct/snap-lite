//! The recorder process. It owns the bar shown while recording, hears commands from the app on its input and answers on its output.
//!
//! No window can be left out of the pictures of the screen here. So the bar goes beside the area, or to another monitor. Where there
//! is no room, it hides while pictures are taken and comes back in a pause.

use std::cell::RefCell;
use std::io::{self, BufRead, Write};
use std::time::Duration;

use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::input::Cursor;
use snaplite_core::overlay::{Monitor, painter};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::discard::Answer;
use snaplite_core::recording::flow::{Command, RecordingRequest};
use snaplite_core::recording::plan::RecordingEnd;
use snaplite_core::recording::protocol::Report;
use snaplite_core::recording::recorder_bar::{self, RecorderBarLayout, RecorderButton, RecorderState};
use snaplite_core::recording::session::MIN_FREE_BYTES;
use snaplite_core::strings;
use x11rb::protocol::Event as Input;
use x11rb::protocol::randr::{ConnectionExt as _, NotifyMask};
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, NotifyMode, ScreenSaver, StackMode};

use super::super::bus::value::options;
use super::super::event_loop::{self, Timer};
use super::super::pane::Pane;
use super::super::portal::{self, Refusal};
use super::super::x::{self, Kind, x};
use super::super::{bus, crash, now, screen, tray};
use super::session::{Event, RecordingSession};
use super::{clicks, countdown, discard, screencast, tip};
use crate::state::settings;

/// How long the desktop takes to show what was below a window that is gone.
const GONE_MS: u32 = 150;
const TICK_MS: u32 = 500;

struct Bar {
    pane: Pane,
    layout: RecorderBarLayout,
    /// On the screen.
    at: Rect,
    shown_at: i64,
}

struct Recorder {
    session: RecordingSession,
    /// What the desktop allowed on Wayland.
    cast: Option<screencast::Session>,
    bar: Option<Bar>,
    area: Rect,
    /// Where they were when it began.
    monitors: Vec<Rect>,
    /// Whether the bar would be in the pictures.
    hides: bool,
    hover: RecorderButton,
    pressed: RecorderButton,
    /// Where the bar was taken hold of, from its corner.
    held: Option<Point>,
    is_stopping: bool,
    has_ended: bool,
    /// Whether the recording was paused already when the user was asked about discarding it.
    was_paused: bool,
}

thread_local! {
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
    static TICK: Timer = const { Timer::new() };
    static HIDING: Timer = const { Timer::new() };
    static GOING_ON: Timer = const { Timer::new() };
}

/// Nothing that waits for the user belongs in here.
fn with<R>(use_it: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
    RECORDER.with_borrow_mut(|r| r.as_mut().map(use_it))
}

impl Recorder {
    fn stage(&self) -> RecorderState {
        RecorderState::new(self.is_stopping, discard::is_open(), self.session.elapsed().is_some(), self.session.is_paused())
    }

    fn button_at(&self, p: Point) -> RecorderButton {
        self.bar.as_ref().map_or(RecorderButton::None, |b| b.layout.button_at(p, self.stage()))
    }
}

/// If the app is gone, nobody hears it.
fn report(report: Report) {
    let mut output = io::stdout().lock();
    let _ = writeln!(output, "{}", report.to_line()).and_then(|()| output.flush());
}

/// Returns the exit code of the process.
pub fn run() -> i32 {
    clicks::leave_out_own_windows();
    let tell = |event| event_loop::post(move || if event == Event::Started { began() } else { ended() });
    let session = match RecordingSession::new(settings(|s| s.recording), MIN_FREE_BYTES, tell) {
        Ok(session) => session,
        Err(e) => {
            crash::log(&format!("the recording: {e}"));
            return 5;
        }
    };
    RECORDER.set(Some(Recorder {
        session,
        cast: None,
        bar: None,
        area: Rect::default(),
        monitors: Vec::new(),
        hides: false,
        hover: RecorderButton::None,
        pressed: RecorderButton::None,
        held: None,
        is_stopping: false,
        has_ended: false,
        was_paused: false,
    }));
    let listen = || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if let Some(command) = Command::from_line(&line) {
                event_loop::post(move || hear(Some(command)));
            }
        }
        event_loop::post(|| hear(None));
    };
    if let Err(e) = std::thread::Builder::new().name("Commands".into()).stack_size(256 * 1024).spawn(listen) {
        crash::log(&format!("the commands: {e}"));
        return 6;
    }
    let root = x().root;
    let _ = x().conn.randr_select_input(root, NotifyMask::SCREEN_CHANGE);
    event_loop::listen(root, |event| {
        if let Input::RandrScreenChangeNotify(_) = event {
            with(|r| {
                if !r.monitors.is_empty() && r.monitors != screen::bounds() {
                    r.session.stop_because(RecordingEnd::DisplayChanged);
                }
            });
        }
    });
    report(Report::Ready);

    event_loop::run();
    // The screen may be gone; what was recorded is not.
    with(|r| {
        r.session.stop();
        r.session.wait(Duration::from_secs(10))
    });
    0
}

fn hear(command: Option<Command>) {
    match command {
        Some(Command::Start(request)) => begin(request),
        // Going on is an answer too, also for a recording that was paused before.
        Some(Command::TogglePause) if discard::is_open() => {
            with(|r| r.was_paused = false);
            discard::answer(Answer::Keep);
        }
        Some(Command::TogglePause) => toggle_pause(),
        // Without the app (killed, or it exited without waiting), the file is finished anyway.
        Some(Command::Stop) | None => stop(),
    }
}

/// The user has chosen: the countdown begins, while the encoder opens behind it.
fn begin(request: RecordingRequest) {
    let area = request.area;
    let countdown = request.setup.countdown;
    let monitor = screen::monitor_at(area);
    with(|r| (r.area, r.monitors) = (area, screen::bounds()));
    keep_awake();
    // The bar shows at once, saying it is preparing, so that the user sees the recording coming; not when it would have to go at once.
    place_bar(&monitor);
    if with(|r| r.hides) == Some(false) || countdown > 0 {
        show_bar();
    }
    let mut permission = None;
    if screen::is_wayland() {
        match screencast::ask(area, request.setup.pointer, stop) {
            Ok((allowed, cast)) => {
                with(|r| r.cast = Some(cast));
                permission = Some(allowed);
            }
            Err(Refusal::Cancelled) => return stop(),
            Err(Refusal::Failed(why)) => {
                crash::log(&why);
                with(|r| r.session.stop_because(RecordingEnd::Failed));
                return;
            }
        }
    }
    if with(|r| r.is_stopping) != Some(false) {
        return; // stopped while the desktop was asking
    }
    let from = now();
    let starts_at = from + countdown as i64 * SECOND;
    with(|r| r.session.begin(request, permission, starts_at));
    countdown::show(area, &monitor, from, starts_at);
    if with(|r| r.hides) == Some(true) {
        HIDING.with(|t| t.start((countdown as u32 * 1000).saturating_sub(GONE_MS), hide_bar));
    }
}

/// Keeps the screen on and the computer awake for as long as this process runs, even with nobody at the mouse.
fn keep_awake() {
    const SUSPEND: u32 = 4;
    const IDLE: u32 = 8;
    let why = strings::tray_tip_recording();
    let asked = vec!["".into(), (SUSPEND | IDLE).into(), options(vec![("reason", why.into())])];
    bus::ask(portal::DESKTOP, portal::PATH, "org.freedesktop.portal.Inhibit", "Inhibit", asked, move |answer| {
        const SAVER: &str = "org.freedesktop.ScreenSaver";
        if answer.is_err() {
            bus::tell(SAVER, "/org/freedesktop/ScreenSaver", SAVER, "Inhibit", vec!["SnapLite".into(), why.into()]);
        }
    });
}

fn began() {
    countdown::close();
    // With what went wrong, if anything did.
    if with(|r| r.bar.is_some()) == Some(true) {
        show_bar();
    }
    report(Report::Started);
}

fn stop() {
    if with(|r| std::mem::replace(&mut r.is_stopping, true)) != Some(false) {
        return;
    }
    countdown::close();
    HIDING.with(Timer::stop);
    GOING_ON.with(Timer::stop);
    discard::take_back();
    with(|r| r.session.stop());
    repaint();
}

/// A slip of the mouse must not cost a video, so the user is asked. The recording is paused meanwhile: the time that takes and the
/// sound that comes with the question do not belong in it.
fn ask_to_discard() {
    let is_paused = || with(|r| r.session.is_paused()).unwrap_or_default();
    let was_paused = is_paused();
    with(|r| r.was_paused = was_paused);
    if !was_paused {
        toggle_pause();
    }
    if !is_paused() {
        return; // it has just ended
    }
    let Some((elapsed, area)) = with(|r| (r.session.elapsed().unwrap_or_default(), r.area)) else { return };
    discard::ask(area, &screen::monitor_at(area), &recorder_bar::elapsed_text(elapsed), was_paused, |answer| {
        if answer == Answer::Discard {
            with(|r| r.session.discard());
            stop();
        } else if with(|r| r.was_paused) == Some(false) {
            toggle_pause();
        }
        repaint();
    });
    repaint();
}

fn toggle_pause() {
    let Some((is_stopping, is_paused, hides)) = with(|r| (r.is_stopping, r.session.is_paused(), r.hides)) else { return };
    if is_stopping {
        return;
    }
    if is_paused {
        // Not before the bar and the question are gone from the screen.
        if hides {
            hide_bar();
        }
        GOING_ON.with(|t| t.start(GONE_MS, change_pause));
    } else {
        change_pause();
        if hides && with(|r| r.session.is_paused()) == Some(true) {
            show_bar();
        }
    }
}

fn change_pause() {
    if with(|r| r.session.toggle_pause()) == Some(true) {
        report(Report::Paused(with(|r| r.session.is_paused()).unwrap_or_default()));
    }
    repaint();
}

fn ended() {
    if with(|r| std::mem::replace(&mut r.has_ended, true)) != Some(false) {
        return;
    }
    countdown::close();
    discard::take_back();
    tip::hide();
    let last = with(|r| {
        (r.cast, r.bar) = (None, None);
        Report::Finished(r.session.end(), r.session.issues())
    });
    last.into_iter().for_each(report);
    event_loop::quit();
}

// ---- the bar

/// Finds out where it goes, and whether that is in the pictures.
fn place_bar(monitor: &Monitor) {
    // Whoever cannot see the bar needs another way to stop. On Wayland the desktop shows one by itself.
    let can_hide = screen::is_wayland() || tray::has_place();
    with(|r| {
        let panel = RecorderBarLayout::new(None, monitor.scale).panel;
        let at = place(panel, r.area, monitor);
        r.hides = can_hide && at.intersects(r.area);
    });
}

fn place(panel: Rect, area: Rect, monitor: &Monitor) -> Rect {
    let at = recorder_bar::place(panel, area, monitor.work, monitor.scale);
    let at = Rect::from_size(at.x, at.y, panel.width(), panel.height());
    if !at.intersects(area) {
        return at;
    }
    let Some(other) = screen::all_monitors().into_iter().find(|m| !m.bounds.intersects(area)) else { return at };
    let work = other.work;
    let x = work.l + (work.width() - panel.width()) / 2;
    Rect::from_size(x, work.b - panel.height() - scaled(24.0, other.scale), panel.width(), panel.height())
}

/// Shows it, or shows it again with what went wrong, where the user has it by then.
fn show_bar() {
    let is_new = with(|r| {
        let monitor = screen::monitor_at(r.area);
        let is_preparing = r.session.elapsed().is_none();
        let key = settings(|s| s.record_hotkey.to_string());
        let note = r.session.issues().short_text().or_else(|| (r.hides && is_preparing).then(|| strings::bar_hides(&key)));
        let layout = RecorderBarLayout::new(note, monitor.scale);
        let panel = layout.panel;
        if let Some(bar) = &mut r.bar {
            // It may have been moved to an edge, and be wider now.
            let work = screen::monitor_at(bar.at).work;
            bar.at = Rect::in_middle(bar.at, work, panel.width(), panel.height());
            bar.pane.place(bar.at);
            bar.pane.round(scaled(8.0, monitor.scale));
            bar.layout = layout;
            return false;
        }
        let at = place(panel, r.area, &monitor);
        // Without the bar, the shortcut and the icon still stop it.
        let Ok(pane) = Pane::new(Kind::Free, "SnapLite", at) else { return false };
        pane.round(scaled(8.0, monitor.scale));
        event_loop::listen(pane.window, on_event);
        x::set_cursor(pane.window, Cursor::Move);
        r.bar = Some(Bar { pane, layout, at, shown_at: now() });
        true
    });
    repaint();
    if is_new == Some(true) {
        with(|r| r.bar.as_ref().map(|b| x::show(b.pane.window)));
        tick();
    }
}

fn hide_bar() {
    TICK.with(Timer::stop);
    tip::hide();
    let gone = with(|r| {
        (r.hover, r.held) = (RecorderButton::None, None);
        r.bar.take()
    });
    drop(gone);
    x().flush();
}

/// Shows how the time passes, and keeps the bar above windows that came up later.
fn tick() {
    if with(|r| r.has_ended || r.bar.is_none()) != Some(false) {
        return;
    }
    let to_front = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    with(|r| r.bar.as_ref().map(|b| x().conn.configure_window(b.pane.window, &to_front).is_ok()));
    if !screen::is_wayland() {
        let _ = x().conn.force_screen_saver(ScreenSaver::RESET); // the screen stays on
    }
    repaint();
    TICK.with(|t| t.start(TICK_MS, tick));
}

fn repaint() {
    let tip = with(|r| {
        let (stage, hover, elapsed) = (r.stage(), r.hover, r.session.elapsed().unwrap_or_default());
        let is_held = r.held.is_some();
        let bar = r.bar.as_mut()?;
        bar.pane.paint(|s| bar.layout.paint(s, stage, elapsed, hover));
        (hover != RecorderButton::None && !is_held && !r.has_ended).then(|| {
            let (stop, pause) = settings(|s| (s.record_hotkey, s.pause_hotkey));
            let (text, scale) = (recorder_bar::tip_of(hover, stage, stop, pause).into_owned(), bar.layout.scale);
            let button = bar.layout.rect_of(hover).offset(bar.at.l, bar.at.t);
            let place = painter::tip_rect(&text, button, bar.at, screen::monitor_at(bar.at).bounds, scale);
            (text, place, scale)
        })
    });
    match tip.flatten() {
        Some((text, place, scale)) => tip::show(&text, place, scale),
        None => tip::hide(),
    }
}

fn hover_over(button: RecorderButton) {
    let changed = with(|r| {
        let changed = std::mem::replace(&mut r.hover, button) != button;
        if changed && let Some(bar) = &r.bar {
            x::set_cursor(bar.pane.window, if button.moves_bar() { Cursor::Move } else { Cursor::Hand });
        }
        changed
    });
    if changed == Some(true) {
        repaint();
    }
}

fn on_event(event: &Input) {
    match event {
        Input::Expose(e) if e.count == 0 => _ = with(|r| r.bar.as_ref().map(|b| b.pane.show_again())),
        // Everything but the buttons moves the bar when dragged, as the title of a window does.
        Input::MotionNotify(e) => {
            let (at, mouse) = (Point::new(e.event_x.into(), e.event_y.into()), Point::new(e.root_x.into(), e.root_y.into()));
            let is_held = with(|r| {
                let (Some(held), Some(bar)) = (r.held, &mut r.bar) else { return false };
                bar.at = Rect::from_size(mouse.x - held.x, mouse.y - held.y, bar.at.width(), bar.at.height());
                bar.pane.place(bar.at);
                true
            });
            if is_held == Some(false) {
                hover_over(with(|r| r.button_at(at)).unwrap_or(RecorderButton::None));
            }
        }
        Input::LeaveNotify(e) if e.mode == NotifyMode::NORMAL => hover_over(RecorderButton::None),
        Input::ButtonPress(e) if e.detail == 1 => {
            x().time.set(e.time);
            let at = Point::new(e.event_x.into(), e.event_y.into());
            with(|r| {
                let button = r.button_at(at);
                // The bar comes where the button that began the recording was: the second half of a double-click there must not cancel
                // it.
                let is_late = r.bar.as_ref().is_some_and(|b| now() - b.shown_at >= discard::DOUBLE_CLICK_TIME);
                if button.moves_bar() {
                    r.held = Some(at);
                } else if is_late {
                    r.pressed = button;
                }
            });
            tip::hide();
        }
        Input::ButtonRelease(e) if e.detail == 1 => {
            let at = Point::new(e.event_x.into(), e.event_y.into());
            let pressed = with(|r| {
                if r.held.take().is_some() {
                    keep_in_reach(r);
                }
                let pressed = std::mem::replace(&mut r.pressed, RecorderButton::None);
                if r.button_at(at) == pressed { pressed } else { RecorderButton::None }
            });
            match pressed {
                Some(RecorderButton::Stop) => stop(),
                Some(RecorderButton::Pause) => toggle_pause(),
                Some(RecorderButton::Discard) => ask_to_discard(),
                _ => {}
            }
        }
        _ => {}
    }
}

/// All of the bar stays on the screen, wherever it was dropped, because it is needed again to stop.
fn keep_in_reach(r: &mut Recorder) {
    if let Some(bar) = &mut r.bar {
        let kept = Rect::in_middle(bar.at, screen::monitor_at(bar.at).work, bar.at.width(), bar.at.height());
        if kept != bar.at {
            bar.at = kept;
            bar.pane.place(kept);
        }
    }
}
