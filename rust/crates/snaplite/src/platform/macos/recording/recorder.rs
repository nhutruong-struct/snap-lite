//! The recorder process. It owns the bar shown while recording, hears commands from the app on its input and answers on its output.
//!
//! Its windows are left out of the video one by one, so the bar can stay where it is, also inside of the area.

use std::cell::RefCell;
use std::io::{self, BufRead, Write};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSEvent, NSScreen};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSActivityOptions, NSNotification, NSObjectProtocol, NSProcessInfo, NSString};
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Cursor;
use snaplite_core::overlay::painter;
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::discard::Answer;
use snaplite_core::recording::flow::{Command, RecordingRequest};
use snaplite_core::recording::plan::RecordingEnd;
use snaplite_core::recording::protocol::Report;
use snaplite_core::recording::recorder_bar::{self, RecorderBarLayout, RecorderButton, RecorderState};
use snaplite_core::recording::session::MIN_FREE_BYTES;
use snaplite_core::strings;

use super::super::event_loop::{self, Timer};
use super::super::pane::{Look, Pane};
use super::super::screen::Displays;
use super::super::view::{At, Mouse, Owner, set_cursor};
use super::super::{be_in_the_background, main_thread, now};
use super::clicks::ClickWatch;
use super::session::{Begin, Event, RecordingSession};
use super::{countdown, discard, tip};
use crate::error_log;
use crate::state::settings;

const TICK_MS: u32 = 500;

struct Bar {
    pane: Pane,
    layout: RecorderBarLayout,
    shown_at: i64,
}

struct Recorder {
    session: RecordingSession,
    bar: Option<Bar>,
    area: Rect,
    /// As they were when it began.
    displays: Option<Displays>,
    clicks: Option<ClickWatch>,
    hover: RecorderButton,
    pressed: RecorderButton,
    /// Where the bar was taken hold of, from its corner.
    held: Option<CGPoint>,
    is_stopping: bool,
    has_ended: bool,
    /// Whether the recording was paused already when the user was asked about discarding it.
    was_paused: bool,
}

thread_local! {
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
    static TICK: Timer = const { Timer::new() };
}

/// Nothing that shows a window belongs in here: it is painted at once then, which needs the recorder too.
fn with<R>(use_it: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
    RECORDER.with(|r| r.try_borrow_mut().ok()?.as_mut().map(use_it))
}

impl Recorder {
    fn stage(&self) -> RecorderState {
        RecorderState::new(self.is_stopping, discard::is_open(), self.session.elapsed().is_some(), self.session.is_paused())
    }

    fn button_at(&self, p: Point) -> RecorderButton {
        self.bar.as_ref().map_or(RecorderButton::None, |b| b.layout.button_at(p, self.stage()))
    }
}

define_class!(
    /// Hears what macOS tells an app.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnapLiteRecorderDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn displays_changed(&self, _: &NSNotification) {
            let as_seen = |d: &Displays| d.0.iter().map(|d| (d.id, d.pixels, d.points)).collect::<Vec<_>>();
            let new = as_seen(&Displays::now());
            with(|r| {
                if r.displays.as_ref().is_some_and(|d| as_seen(d) != new) {
                    r.session.stop_because(RecordingEnd::DisplayChanged);
                }
            });
        }

        /// The user logs out. What was recorded is finished.
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            with(|r| {
                r.session.stop();
                r.session.wait(Duration::from_secs(10))
            });
        }
    }
);

/// If the app is gone, nobody hears it.
fn report(report: Report) {
    let mut output = io::stdout().lock();
    let _ = writeln!(output, "{}", report.to_line()).and_then(|()| output.flush());
}

pub fn run() {
    be_in_the_background();
    let tell = |event| event_loop::post(move || if event == Event::Started { began() } else { ended() });
    let session = match RecordingSession::new(MIN_FREE_BYTES, tell) {
        Ok(session) => session,
        Err(e) => {
            error_log::log(&format!("the recording: {e}"));
            std::process::exit(5);
        }
    };
    RECORDER.set(Some(Recorder {
        session,
        bar: None,
        area: Rect::default(),
        displays: None,
        clicks: None,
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
        error_log::log(&format!("the commands: {e}"));
        std::process::exit(6);
    }
    let app = NSApplication::sharedApplication(main_thread());
    // SAFETY: that is how an object is made.
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(main_thread()), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    report(Report::Ready);
    app.run();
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

/// The user has chosen: the countdown begins, while the stream opens behind it.
fn begin(request: RecordingRequest) {
    let (area, setup) = (request.area, request.setup.effective());
    let displays = Displays::now();
    let Some(&display) = displays.with_most_of(area) else {
        with(|r| r.session.stop_because(RecordingEnd::Failed));
        return;
    };
    let clicks = (setup.click_mark || setup.click_sound).then(|| ClickWatch::new(area, displays.clone()));
    let its_clicks = clicks.as_ref().map(|c| c.clicks.clone());
    with(|r| (r.area, r.displays, r.clicks) = (area, Some(displays.clone()), clicks));
    keep_awake();
    // The bar shows at once, saying it is preparing, so that the user sees the recording coming. All windows have to be there before
    // the stream begins, which leaves them out.
    let left_out = vec![show_bar(&displays), tip::prepare(), discard::prepare()];
    let from = now();
    let starts_at = from + setup.countdown as i64 * SECOND;
    let begin = Begin { request, display, displays: displays.clone(), left_out, clicks: its_clicks, chosen_at: from, starts_at };
    with(|r| r.session.begin(begin));
    countdown::show(area, &displays, from, starts_at);
}

/// Keeps the screen on and the Mac awake for as long as this process runs, even with nobody at the mouse.
fn keep_awake() {
    let what = NSActivityOptions::UserInitiated | NSActivityOptions::IdleDisplaySleepDisabled | NSActivityOptions::LatencyCritical;
    let why = NSString::from_str(strings::tray_tip_recording());
    // It ends when it is given back, which is when the process ends.
    std::mem::forget(NSProcessInfo::processInfo().beginActivityWithOptions_reason(what, &why));
}

fn began() {
    countdown::close();
    lay_out_bar(); // with what went wrong, if anything did
    report(Report::Started);
}

fn stop() {
    if with(|r| std::mem::replace(&mut r.is_stopping, true)) != Some(false) {
        return;
    }
    countdown::close();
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
    discard::ask(area, &Displays::now(), &recorder_bar::elapsed_text(elapsed), was_paused, |answer| {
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
    if with(|r| !r.is_stopping && r.session.toggle_pause()) == Some(true) {
        report(Report::Paused(with(|r| r.session.is_paused()).unwrap_or_default()));
    }
    repaint();
}

fn ended() {
    if with(|r| std::mem::replace(&mut r.has_ended, true)) != Some(false) {
        return;
    }
    if let Some(last) = with(|r| Report::Finished(r.session.end(), r.session.issues())) {
        report(last);
    }
    std::process::exit(0);
}

// ---- the bar

struct Shown;

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        with(|r| {
            let (stage, hover, elapsed) = (r.stage(), r.hover, r.session.elapsed().unwrap_or_default());
            if let Some(bar) = &r.bar {
                bar.layout.paint(&mut to.surface_for(area), stage, elapsed, hover);
            }
        });
    }

    fn mouse(&self, what: Mouse, at: At) {
        on_mouse(what, at.view);
    }

    /// It was moved to a display with another number of pixels for each point.
    fn looks_changed(&self) {
        event_loop::post(lay_out_bar);
    }
}

fn layout_for(scale: f32) -> RecorderBarLayout {
    let note = with(|r| r.session.issues().short_text()).flatten();
    RecorderBarLayout::new(note, scale)
}

fn size_of(layout: &RecorderBarLayout) -> CGSize {
    let points = |v: i32| v as f64 / layout.scale as f64;
    CGSize::new(points(layout.panel.width()), points(layout.panel.height()))
}

/// Returns the number of its window.
fn show_bar(displays: &Displays) -> isize {
    let area = with(|r| r.area).unwrap_or_default();
    let Some(display) = displays.with_most_of(area) else { return 0 };
    let layout = layout_for(display.scale as f32);
    let at = recorder_bar::place(layout.panel, area, display.work_pixels(), layout.scale);
    let frame = displays.to_app_kit(Rect::from_size(at.x, at.y, layout.panel.width(), layout.panel.height()));
    let pane = Pane::new(Box::new(Shown), frame, Look { radius: 8.0, ..Look::default() });
    let panel = pane.panel.clone();
    with(|r| r.bar = Some(Bar { pane, layout, shown_at: now() }));
    panel.orderFrontRegardless();
    tick();
    panel.windowNumber()
}

/// Makes it as large as what it says now, where the user has it by then.
fn lay_out_bar() {
    let Some(panel) = with(|r| r.bar.as_ref().map(|b| b.pane.panel.clone())).flatten() else { return };
    let layout = layout_for(panel.backingScaleFactor() as f32);
    let (old, size) = (panel.frame(), size_of(&layout));
    with(|r| r.bar.as_mut().map(|b| b.layout = layout));
    if old.size != size {
        // Its middle and its upper edge stay.
        let corner = CGPoint::new(old.mid().x - size.width / 2.0, old.max().y - size.height);
        panel.setFrame_display(in_reach(CGRect::new(corner, size), panel.screen()), false);
    }
    repaint();
}

/// All of the bar stays on the screen, wherever it was dropped, because it is needed again to stop.
fn in_reach(frame: CGRect, screen: Option<Retained<NSScreen>>) -> CGRect {
    let Some(work) = screen.map(|s| s.visibleFrame()) else { return frame };
    let keep = |at: f64, length: f64, from: f64, to: f64| at.min(to - length).max(from);
    let x = keep(frame.origin.x, frame.size.width, work.min().x, work.max().x);
    let y = keep(frame.origin.y, frame.size.height, work.min().y, work.max().y);
    CGRect::new(CGPoint::new(x, y), frame.size)
}

/// Shows how the time passes.
fn tick() {
    if with(|r| r.has_ended) != Some(false) {
        return;
    }
    repaint();
    TICK.with(|t| t.start(TICK_MS, tick));
}

fn repaint() {
    let tip = with(|r| {
        let (stage, hover) = (r.stage(), r.hover);
        let bar = r.bar.as_ref()?;
        bar.pane.repaint();
        if hover == RecorderButton::None || r.held.is_some() || r.has_ended {
            return None;
        }
        let (stop, pause) = settings(|s| (s.record_hotkey, s.pause_hotkey));
        let (text, scale) = (recorder_bar::tip_of(hover, stage, stop, pause).into_owned(), bar.layout.scale);
        // Everything in pixels from the upper left corner of the screen where the bar is.
        let (screen, frame, pixels) = (bar.pane.panel.screen()?.frame(), bar.pane.frame(), scale as f64);
        let left = ((frame.min().x - screen.min().x) * pixels).round() as i32;
        let top = ((screen.max().y - frame.max().y) * pixels).round() as i32;
        let size = |v: f64| (v * pixels).round() as i32;
        let all = Rect::new(0, 0, size(screen.size.width), size(screen.size.height));
        let place = painter::tip_rect(&text, bar.layout.rect_of(hover).offset(left, top), bar.layout.panel.offset(left, top), all, scale);
        let corner = CGPoint::new(screen.min().x + place.l as f64 / pixels, screen.max().y - place.b as f64 / pixels);
        let size = CGSize::new(place.width() as f64 / pixels, place.height() as f64 / pixels);
        Some((text, place.offset(-place.l, -place.t), CGRect::new(corner, size), scale))
    });
    match tip.flatten() {
        Some((text, size, frame, scale)) => tip::show(&text, size, frame, scale),
        None => tip::hide(),
    }
}

fn hover_over(button: RecorderButton) {
    if with(|r| std::mem::replace(&mut r.hover, button) != button) == Some(true) {
        repaint();
    }
    set_cursor(if button.moves_bar() { Cursor::Move } else { Cursor::Hand });
}

fn on_mouse(what: Mouse, at: Point) {
    let mouse = NSEvent::mouseLocation();
    let panel = || with(|r| r.bar.as_ref().map(|b| b.pane.panel.clone())).flatten();
    match what {
        // Everything but the buttons moves the bar when dragged, as the title of a window does.
        Mouse::Move => match (with(|r| r.held).flatten(), panel()) {
            (Some(held), Some(panel)) => panel.setFrameOrigin(CGPoint::new(mouse.x - held.x, mouse.y - held.y)),
            _ => hover_over(with(|r| r.button_at(at)).unwrap_or(RecorderButton::None)),
        },
        Mouse::Left => {
            if with(|r| r.held.is_none() && std::mem::replace(&mut r.hover, RecorderButton::None) != RecorderButton::None) == Some(true) {
                repaint();
            }
        }
        Mouse::Down => {
            with(|r| {
                let button = r.button_at(at);
                let Some(bar) = &r.bar else { return };
                if button.moves_bar() {
                    let corner = bar.pane.frame().origin;
                    r.held = Some(CGPoint::new(mouse.x - corner.x, mouse.y - corner.y));
                } else if now() - bar.shown_at >= discard::DOUBLE_CLICK_TIME {
                    // The bar comes where the button that began the recording was: the second half of a double-click there must not
                    // cancel it.
                    r.pressed = button;
                }
            });
            tip::hide();
        }
        Mouse::Up => {
            let (was_held, pressed) = with(|r| {
                let pressed = std::mem::replace(&mut r.pressed, RecorderButton::None);
                (r.held.take().is_some(), if r.button_at(at) == pressed { pressed } else { RecorderButton::None })
            })
            .unwrap_or((false, RecorderButton::None));
            if was_held && let Some(panel) = panel() {
                panel.setFrame_display(in_reach(panel.frame(), panel.screen()), false);
            }
            match pressed {
                RecorderButton::Stop => stop(),
                RecorderButton::Pause => toggle_pause(),
                RecorderButton::Discard => ask_to_discard(),
                _ => {}
            }
        }
        _ => {}
    }
}
