//! What the main thread waits for: events of windows, messages of the desktop, timers, and work that other threads hand over.
//!
//! A dialog can wait for its answer in a loop of its own, during which everything else goes on. What a handler has borrowed must be
//! free again before it opens one.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::os::fd::{AsRawFd, RawFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{AtomEnum, PropMode};
use x11rb::wrapper::ConnectionExt as _;

use super::{bus, now, x};

type Work = Box<dyn FnOnce() + Send>;
type Handler = Rc<dyn Fn(&Event)>;

const MS: i64 = 10_000;

struct Due {
    id: u64,
    at: i64,
    work: Box<dyn FnOnce()>,
}

thread_local! {
    static TIMERS: RefCell<Vec<Due>> = const { RefCell::new(Vec::new()) };
    static LAST_ID: Cell<u64> = const { Cell::new(0) };
    static WINDOWS: RefCell<HashMap<u32, Handler>> = RefCell::default();
    /// Events that were read but not handled yet.
    static WAITING: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static IS_OVER: Cell<bool> = const { Cell::new(false) };
}

static POSTED: Mutex<Vec<Work>> = Mutex::new(Vec::new());
static WAKER: OnceLock<[RawFd; 2]> = OnceLock::new();

/// Its two ends; what is written into it wakes the main thread up.
fn waker() -> [RawFd; 2] {
    *WAKER.get_or_init(|| {
        let mut ends = [-1; 2];
        // SAFETY: there is room for both.
        unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) };
        ends
    })
}

static IS_ASKED_TO_END: AtomicBool = AtomicBool::new(false);
static WAKER_IN: AtomicI32 = AtomicI32::new(-1);

/// When the session ends, or somebody asks the program to end, it ends as from its menu, and keeps what the user chose meanwhile.
pub fn end_when_asked() {
    extern "C" fn asked(_: libc::c_int) {
        IS_ASKED_TO_END.store(true, Ordering::Relaxed);
        // SAFETY: writing to a pipe is all a signal may do, and does here.
        unsafe { libc::write(WAKER_IN.load(Ordering::Relaxed), [0u8].as_ptr().cast(), 1) };
    }
    WAKER_IN.store(waker()[1], Ordering::Relaxed);
    let handler = asked as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: the handler only does what a signal may.
        let before = unsafe { libc::signal(signal, handler) };
        // Started with `nohup`, it goes on when its terminal closes.
        if before == libc::SIG_IGN {
            // SAFETY: as it was.
            unsafe { libc::signal(signal, libc::SIG_IGN) };
        }
    }
}

/// Has the main thread do something. May be called from every thread.
pub fn post(work: impl FnOnce() + Send + 'static) {
    POSTED.lock().unwrap_or_else(PoisonError::into_inner).push(Box::new(work));
    // SAFETY: one byte is written from a buffer of one. When the pipe is full, the main thread will wake up anyway.
    unsafe { libc::write(waker()[1], [0u8].as_ptr().cast(), 1) };
}

/// Something that happens later, once. Starting it again puts it off.
pub struct Timer(Cell<u64>);

impl Timer {
    pub const fn new() -> Self {
        Self(Cell::new(0))
    }

    pub fn start(&self, ms: u32, work: impl FnOnce() + 'static) {
        self.stop();
        self.0.set(after(ms, work));
    }

    pub fn stop(&self) {
        let id = self.0.replace(0);
        if id != 0 {
            let gone = TIMERS.with_borrow_mut(|all| all.iter().position(|t| t.id == id).map(|i| all.remove(i)));
            drop(gone);
        }
    }
}

fn after(ms: u32, work: impl FnOnce() + 'static) -> u64 {
    let id = LAST_ID.get() + 1;
    LAST_ID.set(id);
    TIMERS.with_borrow_mut(|all| all.push(Due { id, at: now() + ms as i64 * MS, work: Box::new(work) }));
    id
}

/// As soon as what is going on now is done.
pub fn soon(work: impl FnOnce() + 'static) {
    after(0, work);
}

/// Who gets the events of a window; of the root window, for shortcuts.
pub fn listen(window: u32, handler: impl Fn(&Event) + 'static) {
    WINDOWS.with_borrow_mut(|all| all.insert(window, Rc::new(handler)));
}

/// Whether it is one of SnapLite's own.
pub fn knows(window: u32) -> bool {
    WINDOWS.with_borrow(|all| all.contains_key(&window))
}

pub fn forget(window: u32) {
    let gone = WINDOWS.with_borrow_mut(|all| all.remove(&window));
    drop(gone);
}

pub fn quit() {
    IS_OVER.set(true);
}

pub fn run() {
    run_until(|| false);
}

/// Handles what comes until that is the case, or until the program is to end.
pub fn run_until(is_done: impl Fn() -> bool) {
    while !is_done() && !IS_OVER.get() {
        step();
    }
}

/// The same, but not for long. Also possible when the program is about to end.
pub fn run_briefly(ms: u32, is_done: impl Fn() -> bool) {
    let (until, timer) = (now() + ms as i64 * MS, Timer::new());
    let was_over = IS_OVER.replace(false);
    timer.start(ms, || ()); // only to wake up
    while !is_done() && now() < until && !IS_OVER.get() {
        step();
    }
    IS_OVER.set(was_over || IS_OVER.get());
}

fn step() {
    // Once: what is still to be done while it ends may run the loop again.
    if IS_ASKED_TO_END.swap(false, Ordering::Relaxed) {
        quit();
    }
    run_timers();
    if IS_OVER.get() {
        return;
    }
    let handled = handle_event() | bus::dispatch() | run_posted();
    if !handled {
        wait();
    }
}

fn run_timers() {
    // Only those that are due now: one that starts itself again must not keep everything else waiting.
    let (moment, newest) = (now(), LAST_ID.get());
    while let Some(due) = TIMERS.with_borrow_mut(|all| {
        let next = (0..all.len()).filter(|&i| all[i].at <= moment && all[i].id <= newest).min_by_key(|&i| (all[i].at, all[i].id))?;
        Some(all.remove(next))
    }) {
        (due.work)();
    }
}

fn run_posted() -> bool {
    let work = std::mem::take(&mut *POSTED.lock().unwrap_or_else(PoisonError::into_inner));
    let any = !work.is_empty();
    work.into_iter().for_each(|work| work());
    any
}

/// The window an event belongs to.
fn window_of(event: &Event) -> Option<u32> {
    Some(match event {
        Event::KeyPress(e) | Event::KeyRelease(e) => e.event,
        Event::ButtonPress(e) | Event::ButtonRelease(e) => e.event,
        Event::MotionNotify(e) => e.event,
        Event::EnterNotify(e) | Event::LeaveNotify(e) => e.event,
        Event::FocusIn(e) | Event::FocusOut(e) => e.event,
        Event::Expose(e) => e.window,
        Event::ConfigureNotify(e) => e.window,
        Event::MapNotify(e) => e.window,
        Event::UnmapNotify(e) => e.window,
        Event::ClientMessage(e) => e.window,
        Event::PropertyNotify(e) => e.window,
        Event::SelectionRequest(e) => e.owner,
        Event::SelectionClear(e) => e.owner,
        Event::SelectionNotify(e) => e.requestor,
        Event::RandrScreenChangeNotify(e) => e.request_window,
        _ => return None,
    })
}

fn read_events() {
    let x = x();
    WAITING.with_borrow_mut(|waiting| {
        while let Ok(Some(event)) = x.conn.poll_for_event() {
            // Only the last place of the mouse matters when several are waiting.
            if let (Some(Event::MotionNotify(before)), Event::MotionNotify(new)) = (waiting.back(), &event)
                && before.event == new.event
            {
                waiting.pop_back();
            }
            waiting.push_back(event);
        }
    });
}

fn handle_event() -> bool {
    read_events();
    let Some(event) = WAITING.with_borrow_mut(VecDeque::pop_front) else { return false };
    match &event {
        Event::MappingNotify(_) => super::keys::forget_layout(),
        Event::MapNotify(e) => super::x::mapped(e.window),
        _ => {}
    }
    super::clipboard::see(&event);
    let handler = window_of(&event).and_then(|window| WINDOWS.with_borrow(|all| all.get(&window).cloned()));
    if let Some(handler) = handler {
        handler(&event);
    }
    true
}

/// What time it is on the clock of the screen, which the answer to a change of a window tells.
pub fn time_there(window: u32) -> u32 {
    let x = x();
    let _ = x.conn.change_property8(PropMode::APPEND, window, AtomEnum::WM_NAME, AtomEnum::STRING, &[]);
    x.sync();
    read_events();
    let time = |e: &Event| if let Event::PropertyNotify(p) = e { (p.window == window).then_some(p.time) } else { None };
    WAITING.with_borrow(|all| all.iter().rev().find_map(time)).unwrap_or(x.time.get())
}

/// Whether the same key is pressed again right away: that is how a key that is held down repeats.
pub fn is_pressed_again(key: u8, time: u32) -> bool {
    read_events();
    WAITING.with_borrow(|all| all.iter().any(|e| matches!(e, Event::KeyPress(p) if p.detail == key && p.time.wrapping_sub(time) < 2)))
}

/// Until there is something to do.
fn wait() {
    let connection = &x().conn;
    let _ = connection.flush();
    let mut sources = vec![
        libc::pollfd { fd: connection.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 },
        libc::pollfd { fd: waker()[0], events: libc::POLLIN, revents: 0 },
    ];
    sources.extend(bus::fd().map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }));
    let next = TIMERS.with_borrow(|all| all.iter().map(|t| t.at).min());
    let ms = next.map_or(-1, |at| ((at - now() + MS - 1) / MS).clamp(0, 1 << 30) as i32);
    // SAFETY: as many are given as there are, and the buffer is as large as it says.
    unsafe {
        libc::poll(sources.as_mut_ptr(), sources.len() as libc::nfds_t, ms);
        if sources[1].revents != 0 {
            let mut bytes = [0u8; 64];
            libc::read(waker()[0], bytes.as_mut_ptr().cast(), bytes.len());
        }
    }
    if sources[0].revents & (libc::POLLHUP | libc::POLLERR) != 0 {
        quit(); // the session is over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timers_go_off_in_their_order_and_can_be_stopped() {
        let said = Rc::new(RefCell::new(String::new()));
        let say = |what: &'static str| {
            let said = said.clone();
            move || said.borrow_mut().push_str(what)
        };
        let (first, second, stopped) = (Timer::new(), Timer::new(), Timer::new());
        second.start(2, say("b"));
        first.start(0, say("a"));
        stopped.start(0, say("x"));
        stopped.stop();
        soon(say("c"));
        std::thread::sleep(std::time::Duration::from_millis(5));
        run_timers();
        assert_eq!(*said.borrow(), "acb");
    }
}
