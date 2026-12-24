//! The recorder process. It owns the bar shown while recording, hears commands from the app on its input and answers on its output.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::sync::{Mutex, PoisonError};
use std::thread;

use snaplite_core::bar;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::{Monitor, painter};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::discard::Answer;
use snaplite_core::recording::flow::{Command, RecordingRequest};
use snaplite_core::recording::plan::{RecordingEnd, RecordingIssues};
use snaplite_core::recording::protocol::Report;
use snaplite_core::recording::recorder_bar::{self, RecorderBarLayout, RecorderButton, RecorderState};
use snaplite_core::recording::session::MIN_FREE_BYTES;
use snaplite_core::strings;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::Shutdown::ShutdownBlockReasonCreate;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

use super::super::dib::Dib;
use super::super::state::settings;
use super::super::{crash, create_window, from_win, mouse, now, point_in, register_class, screen};
use super::session::{Event, RecordingSession};
use super::{BAR_CLASS, countdown, discard, is_over, keep_out_of_captures, place_in, tip};

/// The app has said something.
const HEARD: u32 = WM_APP + 1;
const BEGAN: u32 = WM_APP + 2;
const ENDED: u32 = WM_APP + 3;
const TICK: usize = 1;
const HOVER_TICK: usize = 2;

/// What the app said. `None` when it is gone.
static COMMANDS: Mutex<VecDeque<Option<Command>>> = Mutex::new(VecDeque::new());

struct State {
    bar: Cell<HWND>,
    session: OnceCell<RecordingSession>,
    layout: RefCell<Option<RecorderBarLayout>>,
    area: Cell<Rect>,
    hover: Cell<RecorderButton>,
    pressed: Cell<RecorderButton>,
    is_stopping: Cell<bool>,
    has_ended: Cell<bool>,
    is_moving: Cell<bool>,
    shown_at: Cell<u64>,
    /// Whether the recording was paused already when the user was asked about discarding it.
    was_paused: Cell<bool>,
    picture: RefCell<Option<Dib>>,
}

thread_local!(static STATE: State = const { State {
    bar: Cell::new(HWND(std::ptr::null_mut())),
    session: OnceCell::new(),
    layout: RefCell::new(None),
    area: Cell::new(Rect::new(0, 0, 0, 0)),
    hover: Cell::new(RecorderButton::None),
    pressed: Cell::new(RecorderButton::None),
    is_stopping: Cell::new(false),
    has_ended: Cell::new(false),
    is_moving: Cell::new(false),
    shown_at: Cell::new(0),
    was_paused: Cell::new(false),
    picture: RefCell::new(None),
} });

fn state<R>(look: impl FnOnce(&State) -> R) -> R {
    STATE.with(look)
}

fn bar_window() -> HWND {
    state(|s| s.bar.get())
}

/// Nothing that calls Windows belongs in here.
fn session<R>(use_it: impl FnOnce(&RecordingSession) -> R) -> Option<R> {
    state(|s| s.session.get().map(use_it))
}

fn stage() -> RecorderState {
    let (has_first_frame, is_paused) = session(|s| (s.elapsed().is_some(), s.is_paused())).unwrap_or_default();
    RecorderState::new(state(|s| s.is_stopping.get()), discard::is_open(), has_first_frame, is_paused)
}

/// If the app is gone, nobody hears it.
fn report(report: Report) {
    let mut output = io::stdout().lock();
    let _ = writeln!(output, "{}", report.to_line()).and_then(|()| output.flush());
}

fn post(hwnd: isize, message: u32) {
    let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), message, WPARAM(0), LPARAM(0)) };
}

/// Returns the exit code of the process.
pub fn run() -> i32 {
    let expected = settings(|s| s.recording);
    register_class(BAR_CLASS, window_proc, HICON::default());
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let bar = match create_window(BAR_CLASS, "SnapLite", style, Rect::default()) {
        Ok(bar) => bar,
        Err(e) => {
            crash::log(&format!("the bar: {e}"));
            return 4;
        }
    };
    state(|s| s.bar.set(bar));
    keep_out_of_captures(bar);
    let number = bar.0 as isize;
    let tell = move |event| post(number, if event == Event::Started { BEGAN } else { ENDED });
    match RecordingSession::new(expected, MIN_FREE_BYTES, tell) {
        Ok(new) => state(|s| _ = s.session.set(new)),
        Err(e) => {
            crash::log(&format!("the recording: {e}"));
            return 5;
        }
    }
    let listen = move || {
        let hear = |command| {
            COMMANDS.lock().unwrap_or_else(PoisonError::into_inner).push_back(command);
            post(number, HEARD);
        };
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if let Some(command) = Command::from_line(&line) {
                hear(Some(command));
            }
        }
        hear(None);
    };
    if let Err(e) = thread::Builder::new().name("Commands".into()).stack_size(64 * 1024).spawn(listen) {
        crash::log(&format!("the commands: {e}"));
        return 6;
    }
    unsafe { SetTimer(Some(bar), TICK, 500, None) };
    report(Report::Ready);

    let mut msg = MSG::default();
    // SAFETY: the usual message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // The file is complete, but the capture and the devices may still be closing.
    session(|s| s.wait(10_000));
    0
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = if crash::is_broken() || hwnd != bar_window() { None } else { handle(hwnd, msg, wp, lp) };
    handled.map_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) }, LRESULT)
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<isize> {
    match msg {
        HEARD => {
            while let Some(command) = COMMANDS.lock().unwrap_or_else(PoisonError::into_inner).pop_front() {
                match command {
                    Some(Command::Start(request)) => begin(request),
                    // Going on is an answer too, also for a recording that was paused before.
                    Some(Command::TogglePause) if discard::is_open() => {
                        state(|s| s.was_paused.set(false));
                        discard::answer(Answer::Keep);
                    }
                    Some(Command::TogglePause) => toggle_pause(),
                    // Without the app (killed, or it exited without waiting), the file is finished anyway.
                    Some(Command::Stop) | None => stop(),
                }
            }
        }
        BEGAN => {
            countdown::close();
            show();
            report(Report::Started);
        }
        ENDED => ended(),
        WM_CLOSE => stop(),
        WM_TIMER if wp.0 == HOVER_TICK => update_hover(), // the mouse may have left the bar without another message
        WM_TIMER => repaint(),
        WM_DISPLAYCHANGE => _ = session(|s| s.stop_because(RecordingEnd::DisplayChanged)),
        WM_QUERYENDSESSION => return Some(1),
        WM_ENDSESSION if wp.0 != 0 => {
            // Windows ends the process once this returns: the file has to be complete by then.
            let _ = unsafe { ShutdownBlockReasonCreate(hwnd, &HSTRING::from(strings::saving_video())) };
            session(|s| {
                s.stop();
                s.wait(5000)
            });
        }
        WM_ERASEBKGND => return Some(1),
        WM_PAINT => paint(hwnd),
        // Everything but the buttons moves the bar when dragged, as the title of a window does.
        WM_NCHITTEST => {
            let moves = button_at(place_in(hwnd, point_in(lp))).moves_bar();
            return Some(if moves { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_SETCURSOR => {
            let shape = if state(|s| s.hover.get()).moves_bar() { IDC_SIZEALL } else { IDC_HAND };
            unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
            return Some(1);
        }
        WM_ENTERSIZEMOVE => {
            state(|s| s.is_moving.set(true));
            tip::hide();
        }
        WM_EXITSIZEMOVE => {
            state(|s| s.is_moving.set(false));
            keep_in_reach();
            repaint();
        }
        WM_MOUSEMOVE | WM_NCMOUSEMOVE => update_hover(),
        WM_LBUTTONDOWN => {
            // The bar comes where the button that began the recording was: the second half of a double-click there must not cancel it.
            let is_late = unsafe { GetTickCount64() } - state(|s| s.shown_at.get()) >= discard::DOUBLE_CLICK_TIME;
            let pressed = if is_late { button_at(point_in(lp)) } else { RecorderButton::None };
            state(|s| s.pressed.set(pressed));
        }
        WM_LBUTTONUP => {
            let pressed = state(|s| s.pressed.replace(RecorderButton::None));
            if button_at(point_in(lp)) == pressed {
                match pressed {
                    RecorderButton::Stop => stop(),
                    RecorderButton::Pause => toggle_pause(),
                    RecorderButton::Discard => ask_to_discard(),
                    RecorderButton::None | RecorderButton::Move => {}
                }
            }
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return None,
    }
    Some(0)
}

/// The user has chosen: the countdown begins, while the encoder and the capture open behind it.
fn begin(request: RecordingRequest) {
    let from = now();
    let starts_at = from + request.setup.countdown as i64 * SECOND;
    state(|s| s.area.set(request.area));
    let area = request.area;
    session(|s| s.begin(request, starts_at));
    // Keeps the screen on and the computer awake while recording, even with nobody at the mouse. A screen that goes dark could also
    // change the display and end the recording.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
    // The bar shows at once, saying it is preparing, so that the user sees the recording coming.
    let monitor = show();
    countdown::show(area, &monitor, from, starts_at);
}

fn stop() {
    if state(|s| s.is_stopping.replace(true)) {
        return;
    }
    countdown::close();
    discard::take_back();
    session(RecordingSession::stop);
    update_hover();
    repaint();
}

/// A slip of the mouse must not cost a video, so the user is asked. The recording is paused meanwhile: the time that takes and the
/// sound that comes with the question do not belong in it.
fn ask_to_discard() {
    let is_paused = || session(RecordingSession::is_paused).unwrap_or_default();
    let was_paused = is_paused();
    state(|s| s.was_paused.set(was_paused));
    if !was_paused {
        toggle_pause();
    }
    if !is_paused() {
        return; // it has just ended
    }
    let length = recorder_bar::elapsed_text(session(RecordingSession::elapsed).flatten().unwrap_or_default());
    let area = state(|s| s.area.get());
    discard::ask(area, &screen::monitor_at(area), &length, was_paused, |answer| {
        if answer == Answer::Discard {
            session(RecordingSession::discard);
            stop();
        } else if !state(|s| s.was_paused.get()) {
            toggle_pause();
        }
        update_hover();
        repaint();
    });
    update_hover();
    repaint();
}

fn toggle_pause() {
    if state(|s| s.is_stopping.get()) || !session(RecordingSession::toggle_pause).unwrap_or_default() {
        return;
    }
    report(Report::Paused(session(RecordingSession::is_paused).unwrap_or_default()));
    repaint();
}

/// Shows the bar at the area, and later with what went wrong, where the user has it by then.
fn show() -> Monitor {
    let issues = session(RecordingSession::issues).unwrap_or(RecordingIssues::NONE);
    let area = state(|s| s.area.get());
    let monitor = screen::monitor_at(area);
    let layout = RecorderBarLayout::new(issues.short_text(), monitor.scale);
    let panel = layout.panel;
    let is_first = state(|s| s.layout.replace(Some(layout))).is_none();
    let at = recorder_bar::place(panel, area, monitor.work, monitor.scale);
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | if is_first { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOMOVE };
    let _ = unsafe { SetWindowPos(bar_window(), Some(HWND_TOPMOST), at.x, at.y, panel.width(), panel.height(), flags) };
    if is_first {
        state(|s| s.shown_at.set(unsafe { GetTickCount64() }));
    } else if !state(|s| s.is_moving.get()) {
        keep_in_reach(); // it may have been moved to an edge, and be wider now with a note
    }
    repaint();
    monitor
}

fn ended() {
    if state(|s| s.has_ended.replace(true)) {
        return;
    }
    countdown::close();
    discard::take_back();
    tip::hide();
    unsafe { SetThreadExecutionState(ES_CONTINUOUS) }; // the screen may turn off again
    let (end, issues) = session(|s| (s.end(), s.issues())).unwrap_or((RecordingEnd::Failed, RecordingIssues::NONE));
    report(Report::Finished(end, issues));
    let _ = unsafe { DestroyWindow(bar_window()) };
}

// ---- the bar

fn button_at(p: Point) -> RecorderButton {
    let stage = stage();
    state(|s| s.layout.borrow().as_ref().map_or(RecorderButton::None, |l| l.button_at(p, stage)))
}

fn bounds(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    from_win(r)
}

/// All of the bar stays on the screen, wherever it was dropped, because it is needed again to stop.
fn keep_in_reach() {
    let (bar, r) = (bar_window(), bounds(bar_window()));
    let kept = Rect::in_middle(r, screen::monitor_at(r).work, r.width(), r.height());
    if kept != r {
        let _ = unsafe { SetWindowPos(bar, None, kept.l, kept.t, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }
}

fn update_hover() {
    let (bar, at) = (bar_window(), mouse());
    let over = if is_over(bar, at) { button_at(place_in(bar, at)) } else { RecorderButton::None };
    if state(|s| s.hover.replace(over)) == over {
        return;
    }
    unsafe {
        if over == RecorderButton::None {
            let _ = KillTimer(Some(bar), HOVER_TICK);
        } else {
            SetTimer(Some(bar), HOVER_TICK, 100, None);
        }
    }
    repaint();
}

fn repaint() {
    let (bar, hover) = (bar_window(), state(|s| s.hover.get()));
    let Some((button, scale)) = state(|s| s.layout.borrow().as_ref().map(|l| (l.rect_of(hover), l.scale))) else { return };
    if state(|s| s.has_ended.get()) {
        return;
    }
    let _ = unsafe { InvalidateRect(Some(bar), None, false) };
    if hover == RecorderButton::None || state(|s| s.is_moving.get()) {
        return tip::hide();
    }
    let (stop, pause) = settings(|s| (s.record_hotkey, s.pause_hotkey));
    let text = recorder_bar::tip_of(hover, stage(), stop, pause);
    let around = bounds(bar);
    let monitor = screen::monitor_at(around).bounds;
    tip::show(&text, painter::tip_rect(&text, button.offset(around.l, around.t), around, monitor, scale), scale);
}

fn paint(hwnd: HWND) {
    let mut about = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut about) };
    let (stage, elapsed) = (stage(), session(RecordingSession::elapsed).flatten().unwrap_or_default());
    state(|s| {
        let layout = s.layout.borrow();
        let Some(layout) = layout.as_ref() else { return };
        let (mut picture, panel) = (s.picture.borrow_mut(), layout.panel);
        if picture.as_ref().is_none_or(|p| p.bitmap.bounds() != panel) {
            *picture = Dib::new(panel.width(), panel.height());
        }
        let Some(picture) = picture.as_mut() else { return };
        picture.finish();
        let surface = &mut picture.bitmap.surface();
        surface.fill(panel, bar::FILL);
        layout.paint(surface, stage, elapsed, s.hover.get());
        picture.copy_to(dc, panel);
    });
    let _ = unsafe { EndPaint(hwnd, &about) };
}
